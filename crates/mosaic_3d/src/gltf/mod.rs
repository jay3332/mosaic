//! Reads models in the format glTF 2.0, as text with other files or as one file.
//!
//! Files can come from anywhere, so nothing in them is taken for granted: whatever they contain, the result is a model or
//! an error, and it takes a limited amount of memory.

mod about;
mod data;
mod packed;
mod surfaces;

use std::sync::Arc;

use mosaic_base::json::Json;

use crate::Error;
use crate::light::{Light, Shape};
use crate::material::Material;
use crate::math::{Matrix, Place, Turn, Vec3, vec3};
use crate::mesh::{Bones, Form, Mesh, Parts, Vertex};
use crate::model::{Between, Change, Channel, Clip, Model, Node, Skin};
use crate::view::Lens;
pub use about::About;
use data::{
    Data, MOST, Result, check, extension, finite, list, number, numbers, object, split, text,
    weight, whole, whole_or,
};
use surfaces::{Made, Surfaces};

/// Extensions that files may need, because this knows them or does nearly the same without them.
const KNOWN: [&str; 16] = [
    "EXT_mesh_gpu_instancing",
    "EXT_meshopt_compression",
    "EXT_texture_webp",
    "KHR_lights_punctual",
    "KHR_materials_clearcoat",
    "KHR_materials_emissive_strength",
    "KHR_materials_ior",
    "KHR_materials_specular",
    "KHR_materials_transmission",
    "KHR_materials_unlit",
    "KHR_materials_variants",
    "KHR_materials_volume",
    "KHR_mesh_quantization",
    "KHR_meshopt_compression",
    "KHR_node_visibility",
    "KHR_texture_transform",
];

/// What a mesh takes in every place where it is shown: about what `Scene` and `Frame` keep for it.
const SHOWN: usize = 640;

/// The meshes of a node.
type Shapes = Vec<(Arc<Mesh>, Arc<Material>)>;

struct Loader<'a> {
    data: Data<'a>,
    surfaces: Surfaces,
    /// Those that were made already.
    meshes: Vec<Option<Shapes>>,
}

impl Model {
    /// Reads a file in the format glTF 2.0: either `.gltf` or `.glb`.
    ///
    /// `file` gets the content of other files that it needs, by their names as seen from the folder of this one. They come
    /// from the file, so check them before you read what isn't meant to be read. Files that are complete by themselves
    /// don't ask.
    ///
    /// # Errors
    /// If the file breaks the rules of the format, needs an extension that isn't known, or would take more than 1 GB.
    pub fn from_gltf(
        bytes: &[u8],
        file: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> std::result::Result<Self, Error> {
        Self::read(bytes, MOST, file)
    }

    /// Reads a file that is complete by itself, and may make the program keep so many bytes in memory.
    ///
    /// # Errors
    /// The same as [`Self::from_gltf`], and if it needs another file.
    pub fn from_glb(bytes: &[u8], most: usize) -> std::result::Result<Self, Error> {
        Self::read(bytes, most, |_| None)
    }

    fn read(
        bytes: &[u8],
        most: usize,
        mut file: impl FnMut(&str) -> Option<Vec<u8>>,
    ) -> std::result::Result<Self, Error> {
        let opened = open(bytes, most)?;
        let json = &opened.json;
        let mut loader = Loader {
            data: opened.data(&mut file)?,
            surfaces: Surfaces::new(json),
            meshes: vec![None; list(json, "meshes").len()],
        };
        loader.surfaces.fetch(&mut loader.data, &mut file)?;
        loader.model()
    }
}

/// A file whose text was read.
struct Opened<'a> {
    json: Json,
    /// The numbers behind the text.
    own: Option<&'a [u8]>,
    /// How much memory the text takes, and how much all may take.
    used: usize,
    most: usize,
}

impl<'a> Opened<'a> {
    fn data(&'a self, file: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<Data<'a>> {
        Data::new(&self.json, self.own, file, self.used, self.most)
    }
}

/// Reads the text of a file, and looks whether it is one that this knows.
fn open(bytes: &[u8], most: usize) -> Result<Opened<'_>> {
    let (text, own) = split(bytes)?;
    let text = std::str::from_utf8(text).unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}');
    let used = weight(text);
    if used > most {
        return Err(Error::TooLarge("a model"));
    }
    let json = Json::parse(text).map_err(|_| Error::Damaged("the file isn't glTF"))?;
    check(&json, &KNOWN)?;
    // Every file says its version. In one of version 1, or one that is something else, nothing would be found.
    let asset = object(&json, "asset");
    let versions = ["minVersion", "version"].map(|name| data::text(asset, name));
    let Some(version) = versions.into_iter().find(|v| !v.is_empty()) else {
        return Err(Error::Damaged("the file isn't glTF"));
    };
    if version.split('.').next() != Some("2") {
        return Err(Error::Unsupported("versions of glTF other than 2".into()));
    }
    for name in list(&json, "extensionsRequired") {
        let name = name.as_str().unwrap_or_default();
        if !KNOWN.contains(&name) {
            return Err(Error::Unsupported(name.into()));
        }
    }
    Ok(Opened {
        json,
        own,
        used,
        most,
    })
}

/// How the nodes of a file are in each other.
struct Tree {
    /// Each one after the one that it is in: its number in the file, and the place of that one in this order.
    order: Vec<(usize, Option<u32>)>,
    /// Which of them are seen, in this order.
    visible: Vec<bool>,
}

impl Tree {
    fn of(json: &Json) -> Result<Self> {
        let all = list(json, "nodes");
        // Those that aren't in the scene can still be bones, so they stay, but nothing of them can be seen.
        let mut inside = vec![false; all.len()];
        for child in all.iter().flat_map(|n| list(n, "children")) {
            let child = child.as_i64().and_then(|c| usize::try_from(c).ok());
            if let Some(inside) = child.and_then(|c| inside.get_mut(c)) {
                *inside = true;
            }
        }
        let roots: Vec<usize> = (0..all.len()).filter(|&i| !inside[i]).collect();
        let order = order(all, &roots)?;
        if order.len() != all.len() {
            return Err(Error::Damaged("a node is in itself"));
        }
        let scene = list(json, "scenes").get(whole_or(json, "scene", 0)?);
        let shown = scene.map(|s| {
            let mut shown = vec![false; all.len()];
            for node in list(s, "nodes") {
                let node = node.as_i64().and_then(|n| usize::try_from(n).ok());
                if let Some(shown) = node.and_then(|n| shown.get_mut(n)) {
                    *shown = true;
                }
            }
            shown
        });
        let mut visible: Vec<bool> = Vec::with_capacity(all.len());
        for &(index, parent) in &order {
            let own = extension(&all[index], "KHR_node_visibility");
            let own = own.and_then(|v| v.get("visible")) != Some(&Json::Bool(false));
            let around = match (parent, &shown) {
                (Some(p), _) => visible[p as usize],
                (None, Some(shown)) => shown[index],
                (None, None) => true,
            };
            visible.push(own && around);
        }
        Ok(Self { order, visible })
    }
}

/// The order in which nodes come after those that they are in, and for each the place of that one in this order.
fn order(nodes: &[Json], roots: &[usize]) -> Result<Vec<(usize, Option<u32>)>> {
    let mut seen = vec![false; nodes.len()];
    let mut out: Vec<(usize, Option<u32>)> = roots.iter().map(|&n| (n, None)).collect();
    let mut at = 0;
    while let Some(&(node, _)) = out.get(at) {
        let Some(j) = nodes.get(node) else {
            return Err(Error::Damaged("a node isn't there"));
        };
        // Then it has two parents, or is in itself.
        if std::mem::replace(&mut seen[node], true) {
            return Err(Error::Damaged("a node is in several others"));
        }
        for child in list(j, "children") {
            let child = child.as_i64().and_then(|c| usize::try_from(c).ok());
            out.push((child.unwrap_or(usize::MAX), Some(at as u32)));
        }
        at += 1;
    }
    Ok(out)
}

/// Where a node is.
fn place(j: &Json) -> Place {
    if let Some(m) = j.get("matrix").and_then(Json::as_arr)
        && m.len() == 16
    {
        let m = numbers(j, "matrix", [0.0; 16]);
        return Place::from_matrix(&matrix(&m));
    }
    Place {
        at: numbers(j, "translation", [0.0; 3]).into(),
        turn: Turn(numbers(j, "rotation", [0.0, 0.0, 0.0, 1.0])).normalized(),
        scale: numbers(j, "scale", [1.0; 3]).into(),
    }
}

/// Of sixteen numbers, column by column, whose last row is always the same.
fn matrix(m: &[f32; 16]) -> Matrix {
    let column = |i: usize| vec3(m[i * 4], m[i * 4 + 1], m[i * 4 + 2]);
    Matrix {
        x: column(0),
        y: column(1),
        z: column(2),
        at: column(3),
    }
}

fn degrees(radians: f32) -> f32 {
    radians.to_degrees()
}

fn camera(j: &Json) -> Option<Lens> {
    let wide = object(j, "perspective");
    let even = object(j, "orthographic");
    match text(j, "type") {
        // Files give the angle of the height, which is the shorter side of most pictures.
        "perspective" => Some(Lens::Angle(degrees(number(wide, "yfov", 0.8)))),
        "orthographic" => Some(Lens::Parallel(2.0 * number(even, "ymag", 1.0))),
        _ => None,
    }
}

fn light(j: &Json) -> Option<Light> {
    let strength = number(j, "intensity", 1.0);
    let ahead = -Vec3::Z;
    let light = match text(j, "type") {
        "directional" => Light::sun(ahead, strength),
        "point" => Light::point(strength),
        "spot" => {
            let cone = object(j, "spot");
            let angle = |key, other| degrees(number(cone, key, other));
            let outer = angle("outerConeAngle", std::f32::consts::FRAC_PI_4);
            let shape = Shape::Spot {
                radius: 0.0,
                inner: angle("innerConeAngle", 0.0),
                outer,
            };
            Light {
                shape,
                ..Light::spot(ahead, outer, strength)
            }
        }
        _ => return None,
    };
    let reach = number(j, "range", 0.0);
    Some(Light { reach, ..light }.colored(numbers(j, "color", [1.0; 3]).into()))
}

/// A list of numbers, or none if it isn't there.
fn optional<const N: usize>(data: &mut Data, j: &Json, key: &str) -> Result<Vec<[f32; N]>> {
    whole(j, key)?.map_or(Ok(Vec::new()), |i| data.numbers(i))
}

/// Where the copies of a mesh are that is in many places of a node.
fn instances(data: &mut Data, lists: &Json) -> Result<Vec<Place>> {
    let at = optional::<3>(data, lists, "TRANSLATION")?;
    let turn = optional::<4>(data, lists, "ROTATION")?;
    let scale = optional::<3>(data, lists, "SCALE")?;
    let count = at.len().max(turn.len()).max(scale.len());
    let place = |i: usize| Place {
        at: at.get(i).copied().unwrap_or_default().into(),
        turn: Turn(turn.get(i).copied().unwrap_or(Turn::NONE.0)).normalized(),
        scale: scale.get(i).copied().unwrap_or([1.0; 3]).into(),
    };
    Ok((0..count).map(place).collect())
}

/// The corners of triangles, from three ways to list them.
fn triangles(mode: usize, mut corners: Vec<u32>) -> Vec<u32> {
    match mode {
        // A strip: every other triangle goes the other way around.
        5 => (2..corners.len())
            .flat_map(|i| {
                let odd = i & 1;
                [corners[i - 2], corners[i - 1 + odd], corners[i - odd]]
            })
            .collect(),
        // A fan around the first one.
        6 => (2..corners.len())
            .flat_map(|i| [corners[i - 1], corners[i], corners[0]])
            .collect(),
        _ => {
            corners.truncate(corners.len() / 3 * 3);
            corners
        }
    }
}

impl Loader<'_> {
    fn model(&mut self) -> Result<Model> {
        let json = self.data.json;
        let all = list(json, "nodes");
        let Tree { order, visible } = Tree::of(json)?;
        // With what is computed for each of them while it moves.
        self.data.spend(all.len(), size_of::<Node>() + 128)?;
        let mut places = vec![0; all.len()];
        let mut nodes = Vec::with_capacity(all.len());
        for (place, &(index, parent)) in order.iter().enumerate() {
            places[index] = place as u32;
            nodes.push(self.node(&all[index], parent, visible[place])?);
        }
        let skins = list(json, "skins").iter();
        let skins = skins
            .map(|s| self.skin(s, &places, &nodes))
            .collect::<Result<_>>()?;
        let clips = list(json, "animations").iter();
        let clips = clips
            .map(|c| self.clip(c, &places, &nodes))
            .collect::<Result<_>>()?;
        for (&(index, _), visible) in order.iter().zip(visible) {
            if visible {
                self.instances(&all[index], places[index], &mut nodes)?;
            }
        }
        let materials = self.surfaces.named(json);
        Ok(Model::new(nodes, skins, clips)?.with_materials(materials))
    }

    fn node(&mut self, j: &Json, parent: Option<u32>, visible: bool) -> Result<Node> {
        let json = self.data.json;
        let mut node = Node {
            name: text(j, "name").into(),
            parent,
            place: place(j),
            ..Node::default()
        };
        if let Some(camera_index) = whole(j, "camera")? {
            node.camera = list(json, "cameras").get(camera_index).and_then(camera);
        }
        if let Some(mesh) = whole(j, "mesh")? {
            let Some(from) = list(json, "meshes").get(mesh) else {
                return Err(Error::Damaged("a mesh isn't there"));
            };
            let count = list(from, "primitives")
                .first()
                .map_or(0, |p| list(p, "targets").len());
            // Once for the node, and once for how it is at some time.
            self.data.spend(count, 2 * size_of::<f32>())?;
            let shares = [j, from].map(|j| list(j, "weights"));
            let shares = if shares[0].is_empty() {
                shares[1]
            } else {
                shares[0]
            };
            let share = |i| shares.get(i).and_then(finite).unwrap_or(0.0);
            node.forms = (0..count).map(share).collect();
            node.skin = whole(j, "skin")?.map(|s| s as u32);
            if visible {
                self.mesh(mesh)?;
                node.parts = self.shapes(mesh, node.skin)?;
            }
        }
        if visible && let Some(own) = extension(j, "KHR_lights_punctual") {
            let lights =
                extension(json, "KHR_lights_punctual").map_or(&[][..], |l| list(l, "lights"));
            node.light = lights.get(whole_or(own, "light", 0)?).and_then(light);
        }
        Ok(node)
    }

    /// Adds nodes for a mesh that is in many places of a node.
    fn instances(&mut self, j: &Json, place: u32, nodes: &mut Vec<Node>) -> Result<()> {
        let Some(many) = extension(j, "EXT_mesh_gpu_instancing") else {
            return Ok(());
        };
        let places = instances(&mut self.data, object(many, "attributes"))?;
        let parts = std::mem::take(&mut nodes[place as usize].parts);
        let each = size_of::<Node>() + 128 + parts.len() * SHOWN;
        self.data.spend(places.len(), each)?;
        nodes.extend(places.into_iter().map(|own| Node {
            parent: Some(place),
            parts: parts.clone(),
            place: own,
            ..Node::default()
        }));
        Ok(())
    }

    /// A list of numbers, or none if it isn't there.
    fn optional<const N: usize>(&mut self, j: &Json, key: &str) -> Result<Vec<[f32; N]>> {
        optional(&mut self.data, j, key)
    }

    fn vectors(&mut self, j: &Json, key: &str) -> Result<Vec<Vec3>> {
        let list = self.optional::<3>(j, key)?;
        Ok(list.into_iter().map(Vec3::from).collect())
    }

    /// The meshes with this number, which were made before, for one more node.
    fn shapes(&mut self, index: usize, skin: Option<u32>) -> Result<Shapes> {
        let made = self.meshes[index].as_deref().unwrap_or_default();
        self.data.spend(made.len(), SHOWN)?;
        let skins = list(self.data.json, "skins");
        let bones = skin.and_then(|s| skins.get(s as usize));
        let bones = bones.map_or(0, |s| list(s, "joints").len());
        self.data.spend(bones, size_of::<Matrix>())?;
        for (mesh, _) in made {
            // Every node bends them for itself. Forms take time then, but no memory.
            if skin.is_some() || mesh.forms() > 0 {
                let each = size_of::<Vertex>().saturating_add(mesh.forms() * 4);
                self.data.spend(mesh.vertices().len(), each)?;
            }
        }
        Ok(made.to_vec())
    }

    /// Makes the meshes with this number, unless they are there already.
    fn mesh(&mut self, index: usize) -> Result<()> {
        if self.meshes[index].is_some() {
            return Ok(());
        }
        let mut out = Vec::new();
        for j in list(&list(self.data.json, "meshes")[index], "primitives") {
            let mode = whole_or(j, "mode", 4)?;
            // Points and lines have no surface.
            if !(4..=6).contains(&mode) {
                continue;
            }
            if extension(j, "KHR_draco_mesh_compression").is_some()
                && whole(j, "indices")?.is_none()
            {
                return Err(Error::Unsupported("KHR_draco_mesh_compression".into()));
            }
            let made = self
                .surfaces
                .material(whole(j, "material")?, &mut self.data)?;
            let left = self.data.left;
            let mut parts = self.parts(j, mode, &made)?;
            if parts.indices.is_empty() {
                // One or two corners are no triangle, but a mesh without a list of them takes all vertices in their order.
                parts = Parts::default();
            }
            let lists = self.data.left;
            self.data.spend(parts.positions.len(), 32)?;
            parts.only_used()?;
            self.data.give_back(lists)?;
            let (count, each) = parts.needs();
            self.data.spend(count, each)?;
            let mesh = Mesh::new(parts)?;
            // The lists that it was made from are gone.
            self.data.give_back(left)?;
            let (count, each) = mesh.keeps();
            self.data.spend(count, each)?;
            self.data.spend(mesh.indices().len(), 16)?;
            out.push((Arc::new(mesh), made.material));
        }
        self.meshes[index] = Some(out);
        Ok(())
    }

    fn parts(&mut self, j: &Json, mode: usize, made: &Made) -> Result<Parts> {
        let lists = object(j, "attributes");
        let positions = self.vectors(lists, "POSITION")?;
        let corners = match whole(j, "indices")? {
            Some(i) => self.data.whole::<1>(i)?.into_flattened(),
            None => {
                self.data.spend(positions.len(), 4)?;
                (0..positions.len() as u32).collect()
            }
        };
        if mode != 4 {
            self.data.spend(corners.len(), 12)?;
        }
        let indices = triangles(mode, corners);
        let [first, second] = made.sets.map(|set| format!("TEXCOORD_{set}"));
        let uvs = self.optional::<2>(lists, &first)?;
        let more_uvs = if first == second {
            Vec::new()
        } else {
            self.optional::<2>(lists, &second)?
        };
        // Those in the file belong to the first places.
        let tangents = if made.sets[0] == 0 {
            self.optional::<4>(lists, "TANGENT")?
        } else {
            Vec::new()
        };
        let colors = match whole(lists, "COLOR_0")? {
            Some(i) if self.data.width(i) == 3 => {
                let colors = self.data.numbers::<3>(i)?;
                self.data.spend(colors.len(), 16)?;
                colors.into_iter().map(|[r, g, b]| [r, g, b, 1.0]).collect()
            }
            Some(i) => self.data.numbers::<4>(i)?,
            None => Vec::new(),
        };
        let normals = self.vectors(lists, "NORMAL")?;
        let forms = list(j, "targets").iter().map(|form| {
            Ok(Form {
                positions: self.vectors(form, "POSITION")?,
                normals: self.vectors(form, "NORMAL")?,
                tangents: self.vectors(form, "TANGENT")?,
            })
        });
        let forms = forms.collect::<Result<_>>()?;
        Ok(Parts {
            bones: self.bones(lists)?,
            positions,
            normals,
            tangents,
            uvs,
            more_uvs,
            colors,
            indices,
            forms,
        })
    }

    /// The four bones with the largest shares, for every vertex.
    fn bones(&mut self, lists: &Json) -> Result<Vec<Bones>> {
        let mut out: Vec<Bones> = Vec::new();
        for (set, key) in ["JOINTS_0", "JOINTS_1"].into_iter().enumerate() {
            let Some(joints) = whole(lists, key)? else {
                break;
            };
            let joints = self.data.whole::<4>(joints)?;
            let shares = self.optional::<4>(lists, ["WEIGHTS_0", "WEIGHTS_1"][set])?;
            if joints.len() != shares.len() || set > 0 && joints.len() != out.len() {
                return Err(Error::Damaged("lists of bones differ in length"));
            }
            self.data
                .spend(joints.len() - out.len(), size_of::<Bones>())?;
            out.resize(joints.len(), Bones::default());
            for ((out, joints), shares) in out.iter_mut().zip(joints).zip(shares) {
                for (bone, share) in joints.into_iter().zip(shares) {
                    let least =
                        (0..4).fold(0, |a, b| if out.shares[b] < out.shares[a] { b } else { a });
                    if share > out.shares[least] {
                        out.shares[least] = share;
                        out.bones[least] = u16::try_from(bone).unwrap_or(u16::MAX);
                    }
                }
            }
        }
        Ok(out)
    }

    fn skin(&mut self, j: &Json, places: &[u32], nodes: &[Node]) -> Result<Skin> {
        let mut bones = Vec::new();
        for joint in list(j, "joints") {
            let joint = joint.as_i64().and_then(|i| usize::try_from(i).ok());
            match joint.and_then(|i| places.get(i)) {
                Some(&place) => bones.push(place),
                None => return Err(Error::Damaged("a bone isn't there")),
            }
        }
        let back = self.optional::<16>(j, "inverseBindMatrices")?;
        // There can be more of them than bones.
        let back = back.iter().take(bones.len()).map(matrix);
        let mut back: Vec<Matrix> = back.collect();
        if back.is_empty() {
            self.data.spend(bones.len(), size_of::<Matrix>())?;
            back.resize(bones.len(), Matrix::IDENTITY);
        }
        let root = match whole(j, "skeleton")? {
            Some(root) => places.get(root).copied(),
            None => self.around(&bones, nodes)?,
        };
        Ok(Skin { bones, back, root })
    }

    /// The nearest node that all of some nodes are in, which can be one of them.
    fn around(&mut self, of: &[u32], nodes: &[Node]) -> Result<Option<u32>> {
        let Some((&first, others)) = of.split_first() else {
            return Ok(None);
        };
        let mut root = first;
        for &other in others {
            let (mut other, mut steps) = (other, 0);
            // Parents come before what is in them.
            while root != other {
                let last = if root > other { &mut root } else { &mut other };
                let Some(parent) = nodes[*last as usize].parent else {
                    return Ok(None);
                };
                *last = parent;
                steps += 1;
            }
            // Many bones that are deep down would take long.
            self.data.spend(steps, 16)?;
        }
        Ok(Some(root))
    }

    fn clip(&mut self, j: &Json, places: &[u32], nodes: &[Node]) -> Result<Clip> {
        let samplers = list(j, "samplers");
        let mut channels = Vec::new();
        for c in list(j, "channels") {
            let target = object(c, "target");
            let change = match text(target, "path") {
                "translation" => Change::At,
                "rotation" => Change::Turn,
                "scale" => Change::Scale,
                "weights" => Change::Forms,
                _ => continue,
            };
            let Some(node) = whole(target, "node")? else {
                continue;
            };
            let sampler = samplers.get(whole_or(c, "sampler", usize::MAX)?);
            let (Some(&node), Some(sampler)) = (places.get(node), sampler) else {
                return Err(Error::Damaged("a movement of something that isn't there"));
            };
            if change == Change::Forms && nodes[node as usize].forms.is_empty() {
                continue;
            }
            let input = whole_or(sampler, "input", usize::MAX)?;
            let output = whole_or(sampler, "output", usize::MAX)?;
            channels.push(Channel {
                node,
                change,
                between: match text(sampler, "interpolation") {
                    "STEP" => Between::Jump,
                    "CUBICSPLINE" => Between::Curved,
                    _ => Between::Straight,
                },
                times: self.data.numbers::<1>(input)?.into_flattened(),
                values: match change {
                    Change::At | Change::Scale => self.data.numbers::<3>(output)?.into_flattened(),
                    Change::Turn => self.data.numbers::<4>(output)?.into_flattened(),
                    Change::Forms => self.data.numbers::<1>(output)?.into_flattened(),
                },
            });
        }
        Ok(Clip {
            name: text(j, "name").into(),
            channels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that are read again and again count each time, also if hardly anything is made of them.
    #[test]
    fn the_same_numbers_again() {
        let primitives = [r#"{"attributes":{"POSITION":0},"indices":1}"#; 10].join(",");
        let json = format!(
            r#"{{"accessors":[{{"componentType":5126,"type":"VEC3","count":1000}},{{"componentType":5125,"type":"SCALAR","count":3}}],
            "meshes":[{{"primitives":[{primitives}]}}]}}"#
        );
        let json = Json::parse(&json).unwrap();
        let read = |passing| {
            let mut data = Data::new(&json, None, &mut |_| None, 0, MOST)?;
            data.passing = passing;
            let mut loader = Loader {
                data,
                surfaces: Surfaces::new(&json),
                meshes: vec![None],
            };
            loader.mesh(0)
        };
        // Each time 12 kB for the positions, 32 to find those that are used, and a bit for the triangle.
        assert_eq!(read(200_000), Err(Error::TooLarge("a model")));
        assert_eq!(read(600_000), Ok(()));
    }

    /// Each node has its shares of the other forms of a mesh, and another list of them for every moment.
    #[test]
    fn many_forms_in_many_nodes() {
        let forms = ["{}"; 1000].join(",");
        let nodes = [r#"{"mesh":0}"#; 10].join(",");
        let json = format!(
            r#"{{"meshes":[{{"primitives":[{{"attributes":{{}},"targets":[{forms}]}}]}}],"nodes":[{nodes}]}}"#
        );
        let json = Json::parse(&json).unwrap();
        let mut loader = Loader {
            data: Data::new(&json, None, &mut |_| None, 0, MOST).unwrap(),
            surfaces: Surfaces::new(&json),
            meshes: vec![None],
        };
        let model = loader.model().unwrap();
        let of_stance = model.stance(&[], &[]).forms;
        assert!(of_stance.iter().all(|forms| forms.len() == 1000));
        let took = MOST - loader.data.left;
        assert!(took >= 10 * 1000 * 4 * 2, "{took}");
    }

    /// Files can have one list of vertices for many meshes. Each keeps only its own.
    #[test]
    fn a_list_for_many_meshes() {
        let at = |i: u8| vec3(f32::from(i), f32::from(i * i), 1.0);
        let mut bytes: Vec<u8> = (1..=6)
            .flat_map(|i| at(i).array())
            .flat_map(f32::to_le_bytes)
            .collect();
        bytes.extend([0, 1, 2, 5, 3, 4]);
        let primitive = |indices| {
            format!(r#"{{"attributes":{{"POSITION":0,"NORMAL":0}},"indices":{indices}}}"#)
        };
        let json = format!(
            r#"{{"buffers":[{{"byteLength":78}}],"bufferViews":[{{"buffer":0,"byteLength":72}},
            {{"buffer":0,"byteOffset":72,"byteLength":3}},{{"buffer":0,"byteOffset":75,"byteLength":3}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"type":"VEC3","count":6}},
            {{"bufferView":1,"componentType":5121,"type":"SCALAR","count":3}},
            {{"bufferView":2,"componentType":5121,"type":"SCALAR","count":3}}],
            "meshes":[{{"primitives":[{},{}]}}]}}"#,
            primitive(1),
            primitive(2)
        );
        let json = Json::parse(&json).unwrap();
        let mut loader = Loader {
            data: Data::new(&json, Some(&bytes), &mut |_| None, 0, MOST).unwrap(),
            surfaces: Surfaces::new(&json),
            meshes: vec![None],
        };
        loader.mesh(0).unwrap();
        let made = loader.meshes[0].as_ref().unwrap();
        for ((mesh, _), (first, indices)) in made.iter().zip([(1, [0, 1, 2]), (4, [2, 0, 1])]) {
            let places: Vec<Vec3> = mesh.vertices().iter().map(|v| v.at).collect();
            assert_eq!(places, [at(first), at(first + 1), at(first + 2)]);
            assert_eq!(mesh.indices(), indices);
        }
        assert_eq!(made.len(), 2);
    }
}
