//! Files in the format glTF that are made here: what they say arrives, and damaged ones never do harm.
#![cfg(feature = "gltf")]

use std::sync::Arc;

use mosaic_3d::{
    Background, Camera, Change, Cover, Edge, Environment, Error, Lens, Model, Painter, Place,
    Playing, Quality, Ray, Scene, Shape, Thing, Vec3, View, vec3,
};

/// The binary part of a file, and where its lists are.
#[derive(Default)]
struct Data {
    bytes: Vec<u8>,
    views: Vec<String>,
    lists: Vec<String>,
}

impl Data {
    fn view(&mut self, bytes: &[u8]) -> usize {
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.views.push(format!(
            r#"{{"buffer":0,"byteOffset":{},"byteLength":{}}}"#,
            self.bytes.len(),
            bytes.len()
        ));
        self.bytes.extend(bytes);
        self.views.len() - 1
    }

    /// A list, whose bytes have the kind `code`.
    fn list(&mut self, code: u32, kind: &str, count: usize, more: &str, bytes: &[u8]) -> usize {
        let view = self.view(bytes);
        self.lists.push(format!(
            r#"{{"bufferView":{view},"componentType":{code},"type":"{kind}","count":{count}{more}}}"#
        ));
        self.lists.len() - 1
    }

    fn floats(&mut self, kind: &str, width: usize, numbers: &[f32]) -> usize {
        let bytes: Vec<u8> = numbers.iter().flat_map(|v| v.to_le_bytes()).collect();
        self.list(5126, kind, numbers.len() / width, "", &bytes)
    }

    /// A complete `.glb` with this text around the lists.
    fn file(&self, json: &str) -> Vec<u8> {
        let mut json = format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}],{json}}}"#,
            self.bytes.len(),
            self.views.join(","),
            self.lists.join(","),
        );
        while json.len() % 4 != 0 {
            json.push(' ');
        }
        let mut data = self.bytes.clone();
        data.resize(data.len().next_multiple_of(4), 0);
        let mut out = b"glTF".to_vec();
        let whole = 12 + 8 + json.len() + 8 + data.len();
        for v in [2, whole as u32, json.len() as u32, 0x4e4f_534a] {
            out.extend(v.to_le_bytes());
        }
        out.extend(json.as_bytes());
        for v in [data.len() as u32, 0x004e_4942] {
            out.extend(v.to_le_bytes());
        }
        out.extend(data);
        out
    }
}

/// A flag of two squares on a pole of two bones, which bends and blows, with a camera and a light.
fn flag() -> Vec<u8> {
    let mut d = Data::default();
    // Six corners from the bottom to the top, two in each row.
    let corners: Vec<f32> = (0..6)
        .flat_map(|i| [(i % 2) as f32, (i / 2) as f32, 0.0])
        .collect();
    let positions = d.floats("VEC3", 3, &corners);
    let indices: Vec<u8> = [0_u16, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5]
        .iter()
        .flat_map(|i| i.to_le_bytes())
        .collect();
    let indices = d.list(5123, "SCALAR", 12, "", &indices);
    // Places in the texture as parts of 1, in one byte each, with two bytes that don't count.
    let uvs: Vec<u8> = (0..6_u8)
        .flat_map(|i| [i % 2 * 255, i / 2 * 127, 9, 9])
        .collect();
    let uv_view = d.view(&uvs);
    d.views[uv_view].insert_str(1, r#""byteStride":4,"#);
    d.lists.push(format!(
        r#"{{"bufferView":{uv_view},"componentType":5121,"normalized":true,"type":"VEC2","count":6}}"#
    ));
    let uvs = d.lists.len() - 1;
    // The upper row hangs on the second bone, and the middle one on both.
    let joints: Vec<u8> = (0..6).flat_map(|_| [0, 1, 0, 0]).collect();
    let joints = d.list(5121, "VEC4", 6, "", &joints);
    let shares: Vec<f32> = [0.0, 0.0, 0.5, 0.5, 1.0, 1.0]
        .iter()
        .flat_map(|&s| [1.0 - s, s, 0.0, 0.0])
        .collect();
    let shares = d.floats("VEC4", 4, &shares);
    #[rustfmt::skip]
    let back = d.floats("MAT4", 16, &[
        1.0, 0.0, 0.0, 0.0,  0.0, 1.0, 0.0, 0.0,  0.0, 0.0, 1.0, 0.0,  0.0, 0.0, 0.0, 1.0,
        1.0, 0.0, 0.0, 0.0,  0.0, 1.0, 0.0, 0.0,  0.0, 0.0, 1.0, 0.0,  0.0, -1.0, 0.0, 1.0,
    ]);
    // A form that moves only the last corner, by 2 towards the viewer.
    let places = d.view(&[5]);
    let values: Vec<u8> = [0.0_f32, 0.0, 2.0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let values = d.view(&values);
    d.lists.push(format!(
        r#"{{"componentType":5126,"type":"VEC3","count":6,"sparse":{{"count":1,"indices":{{"bufferView":{places},"componentType":5121}},"values":{{"bufferView":{values}}}}}}}"#
    ));
    let form = d.lists.len() - 1;
    let times = d.floats("SCALAR", 1, &[0.0, 1.0]);
    let quarter = std::f32::consts::FRAC_1_SQRT_2;
    let turns = d.floats("VEC4", 4, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, quarter, quarter]);
    let blows = d.floats("SCALAR", 1, &[0.0, 1.0]);
    let picture = mosaic_image::Pixels {
        width: 2,
        height: 1,
        data: vec![255, 0, 0, 255, 0, 0, 255, 255],
    };
    let picture = d.view(&mosaic_image::encode_png(&picture).unwrap());
    d.file(&format!(
        r#""scene":0,"scenes":[{{"nodes":[0,3,4]}}],
        "nodes":[
            {{"name":"flag","mesh":0,"skin":0}},
            {{"name":"low","children":[2]}},
            {{"name":"high","translation":[0,1,0]}},
            {{"children":[1]}},
            {{"name":"eye","translation":[0.5,1,8],"camera":0,"extensions":{{"KHR_lights_punctual":{{"light":0}}}}}}
        ],
        "meshes":[{{"primitives":[{{
            "attributes":{{"POSITION":{positions},"TEXCOORD_0":{uvs},"JOINTS_0":{joints},"WEIGHTS_0":{shares}}},
            "indices":{indices},"material":0,"targets":[{{"POSITION":{form}}}]
        }}]}}],
        "skins":[{{"joints":[1,2],"inverseBindMatrices":{back}}}],
        "animations":[{{"name":"wave",
            "samplers":[{{"input":{times},"output":{turns}}},{{"input":{times},"output":{blows}}}],
            "channels":[
                {{"sampler":0,"target":{{"node":2,"path":"rotation"}}}},
                {{"sampler":1,"target":{{"node":0,"path":"weights"}}}}
            ]}}],
        "images":[{{"bufferView":{picture},"mimeType":"image/png"}}],
        "samplers":[{{"magFilter":9728,"wrapS":33071,"wrapT":33648}}],
        "textures":[{{"source":0,"sampler":0}}],
        "materials":[{{"doubleSided":true,"alphaMode":"MASK","alphaCutoff":0.25,
            "pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}},"roughnessFactor":0.7,"metallicFactor":0}}}}],
        "cameras":[{{"type":"perspective","perspective":{{"yfov":0.5,"znear":0.1}}}}],
        "extensionsUsed":["KHR_lights_punctual"],
        "extensions":{{"KHR_lights_punctual":{{"lights":[{{"type":"spot","intensity":30,"color":[1,1,0.5]}}]}}}}"#
    ))
}

/// The same one, packed by `npx gltfpack -cz -kn` 1.3.
const PACKED: &[u8] = include_bytes!("flag.glb");

fn read(file: &[u8]) -> Result<Model, Error> {
    Model::from_gltf(file, |_| None)
}

#[test]
fn a_complete_file() {
    let model = read(&flag()).unwrap();
    let node = |name: &str| {
        let nodes = model.nodes();
        nodes.iter().position(|n| n.name == name).unwrap()
    };
    let flag = &model.nodes()[node("flag")];
    let (mesh, material) = &flag.parts[0];
    assert_eq!(mesh.triangles(), 4);
    assert_eq!(material.cover, Cover::Cut(0.25));
    assert!(material.both_sides);
    assert_eq!((material.roughness, material.metal), (0.7, 0.0));
    let color = &material.textures.color.as_ref().unwrap().texture();
    assert_eq!(color.size(), (2, 1));
    assert_eq!(color.look().edges, [Edge::Hold, Edge::Mirror]);
    assert!(color.look().sharp);
    let high = &model.nodes()[node("high")];
    assert_eq!(high.parent, Some(node("low") as u32));
    let eye = &model.nodes()[node("eye")];
    assert!(matches!(eye.camera, Some(Lens::Angle(a)) if (a - 28.65).abs() < 0.01));
    let light = eye.light.unwrap();
    assert!(matches!(light.shape, Shape::Spot { outer, .. } if (outer - 45.0).abs() < 0.01));
    assert_eq!((light.strength, light.color), (30.0, vec3(1.0, 1.0, 0.5)));
    let wave = model.clip("wave").unwrap();
    let clip = &model.clips()[wave];
    assert_eq!(clip.length(), 1.0);
    assert_eq!(clip.channels[0].change, Change::Turn);
    assert_eq!(clip.channels[1].node as usize, node("flag"));
}

#[test]
fn movements_can_be_hit() {
    hit_the_flag(&flag());
}

#[test]
fn a_packed_file() {
    hit_the_flag(PACKED);
    // A `.glb` whose text says something else of the same length.
    let with = |old: &str, new: &str| {
        assert_eq!(old.len(), new.len());
        let mut file = PACKED.to_vec();
        let at = file.windows(old.len()).position(|w| w == old.as_bytes());
        file[at.expect(old)..][..new.len()].copy_from_slice(new.as_bytes());
        read(&file).map_err(|error| error.to_string())
    };
    let unknown = Err("damaged: numbers that are packed in an unknown way".to_owned());
    let damaged = Err("damaged: packed numbers are damaged".to_owned());
    assert_eq!(with("TRIANGLES", "TRIANGLEZ").map(drop), unknown);
    assert_eq!(with("QUATERNION", "QUATERNIOM").map(drop), unknown);
    assert_eq!(with("\"TRIANGLES\"", "\"INDICES\"  ").map(drop), damaged);
    assert_eq!(with("\"count\":12", "\"count\":99").map(drop), damaged);
}

/// Bends the flag and lets it blow, and looks where its corner is.
fn hit_the_flag(file: &[u8]) {
    let mut scene = Scene::new();
    let model = Arc::new(read(file).unwrap());
    let id = scene.add(Thing::Model(model.clone(), Vec::new()), Place::ORIGIN);
    let ahead = |x: f32, y: f32| Ray {
        from: vec3(x, y, 10.0),
        to: -Vec3::Z,
    };
    let hit = scene.hit(&ahead(0.9, 1.9)).unwrap();
    assert!(hit.at.z.abs() < 1e-3, "{hit:?}");
    assert!(scene.hit(&ahead(-0.9, 1.9)).is_none());
    // At the end the upper bone has turned by a quarter to the left, and the corner has come nearer.
    let mut playing = Playing::new(0, 1.0);
    playing.repeat = false;
    scene.set_thing(id, Thing::Model(model, vec![playing]));
    assert_eq!(scene.hit(&ahead(0.9, 1.9)), None);
    // The last corner was at (1, 2), so it is at (-1, 2) now, 2 nearer.
    let hit = scene.hit(&ahead(-0.95, 1.95)).unwrap();
    assert!(hit.at.z > 1.6, "{hit:?}");
}

#[test]
fn other_files() {
    // The same triangle with its numbers in the text, in another file, and nowhere.
    let numbers: Vec<u8> = [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let file = |uri: &str| {
        format!(
            r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":36,"uri":"{uri}"}}],
            "bufferViews":[{{"buffer":0,"byteLength":36}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"type":"VEC3","count":3}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"nodes":[{{"mesh":0}}]}}"#
        )
    };
    let inside = file(
        "data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAA",
    );
    let model = read(inside.as_bytes()).unwrap();
    let bounds = model.nodes()[0].parts[0].0.bounds();
    assert_eq!((bounds.min, bounds.max), (Vec3::ZERO, vec3(1.0, 1.0, 0.0)));
    let mut asked = Vec::new();
    let outside = file("my%20numbers.bin");
    let model = Model::from_gltf(outside.as_bytes(), |name| {
        asked.push(name.to_owned());
        Some(numbers.clone())
    });
    assert_eq!(asked, ["my numbers.bin"]);
    assert_eq!(model.unwrap().nodes()[0].parts[0].0.bounds(), bounds);
    let error = read(outside.as_bytes()).unwrap_err();
    assert_eq!(error.to_string(), "can't be read: my numbers.bin");
}

#[test]
fn what_is_refused() {
    let refused = |text: &str| read(text.as_bytes()).unwrap_err().to_string();
    for other in [
        "nonsense",
        "{}",
        r#"{"extensionsRequired":["KHR_draco_mesh_compression"]}"#,
    ] {
        assert_eq!(refused(other), "damaged: the file isn't glTF");
    }
    // What makes a text glTF, and the rest of it.
    let error = |json: &str| refused(&json.replacen('{', r#"{"asset":{"version":"2.0"},"#, 1));
    assert_eq!(
        error(r#"{"extensionsRequired":["KHR_draco_mesh_compression"]}"#),
        "not supported: KHR_draco_mesh_compression"
    );
    for circle in [
        r#"{"nodes":[{"children":[0]}]}"#,
        r#"{"nodes":[{"children":[1]},{"children":[0]}]}"#,
        r#"{"nodes":[{"children":[2]},{"children":[2]},{}]}"#,
    ] {
        assert!(error(circle).starts_with("damaged: "), "{circle}");
    }
    // Few bytes that ask for much: numbers that aren't in the file are 0, however many there are.
    let many = r#"{"accessors":[{"componentType":5126,"type":"VEC3","count":4000000000}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],"nodes":[{"mesh":0}]}"#;
    assert_eq!(error(many), "too large: a model");
    let empty = vec!["{}"; 1000].join(",");
    let meshes = vec![r#"{"mesh":0}"#; 300_000].join(",");
    let forms = format!(
        r#"{{"accessors":[{{"componentType":5126,"type":"VEC3","count":3}}],"meshes":[{{"primitives":[
        {{"attributes":{{"POSITION":0}},"targets":[{empty}]}}]}}],"nodes":[{meshes}]}}"#
    );
    assert_eq!(error(&forms), "too large: a model");
}

/// Numbers that look random: xorshift by Marsaglia, 2003.
struct Random(u64);

impl Random {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as usize % below
    }
}

/// Reads a file, and if that works, moves, hits and paints it.
fn use_all(file: &[u8], painter: &mut Painter) -> bool {
    let Ok(model) = read(file) else { return false };
    let playing = (0..model.clips().len()).map(|c| Playing::new(c, 0.6));
    let mut scene = Scene::new();
    let thing = Thing::Model(Arc::new(model), playing.collect());
    scene.add(thing, Place::ORIGIN);
    let camera = Camera::showing(&scene.bounds(), vec3(0.2, -0.1, -1.0), 30.0);
    let mut view = View::new(24, 24, camera);
    view.background = Background::Color([0.0, 0.0, 0.0, 1.0]);
    view.quality = Quality::LOW;
    scene.hit_in(&view, 12.0, 12.0);
    painter.paint_with(&mut scene, &view, 1);
    true
}

#[test]
fn damaged_files() {
    damage(&flag());
    damage(PACKED);
}

fn damage(file: &[u8]) {
    let mut painter = Painter::new();
    assert!(use_all(file, &mut painter));
    for end in (0..file.len()).step_by(37) {
        assert!(!use_all(&file[..end], &mut painter));
    }
    let count = std::env::var("FILES").map_or(1500, |v| v.parse().unwrap());
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut read = 0;
    let text = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    for _ in 0..count {
        let mut file = file.to_vec();
        for _ in 0..=random.next(4) {
            match random.next(5) {
                // Any byte.
                0 => {
                    let at = random.next(file.len());
                    file[at] = random.next(256) as u8;
                }
                // A digit in the text becomes another one, so that it still means something.
                1 | 2 => {
                    let start = random.next(text);
                    if let Some(at) = (20 + start..20 + text).find(|&i| file[i].is_ascii_digit()) {
                        file[at] = b"0123456789-."[random.next(12)];
                    }
                }
                // A number of the lists becomes a strange one.
                3 => {
                    let at = 28 + text + random.next((file.len() - 28 - text) / 4) * 4;
                    let strange = [f32::NAN, f32::INFINITY, -1e38, 1e-40, 1e20, -0.0];
                    file[at..at + 4].copy_from_slice(&strange[random.next(6)].to_le_bytes());
                }
                // A part of the text is there twice, in the place of another.
                _ => {
                    let length = random.next(40);
                    let (from, to) = (20 + random.next(text - 40), 20 + random.next(text - 40));
                    file.copy_within(from..from + length, to);
                }
            }
        }
        read += usize::from(use_all(&file, &mut painter));
    }
    // Otherwise this test would only show that nothing is read.
    println!("{read} of {count} could be read");
    assert!(read > count / 10, "{read}");
}

/// Every packed model in the folder that `PACKED_MODELS` names, next to what `tools/unpacked.mjs` makes of it.
#[test]
fn packed_models() {
    let Ok(folder) = std::env::var("PACKED_MODELS") else {
        return;
    };
    let mut painter = Painter::new();
    let mut paint = |path: &std::path::Path| {
        let bytes = std::fs::read(path).unwrap();
        let model = read(&bytes).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let clip = model.clips().first();
        let playing = clip.map(|c| Playing::new(0, c.length() * 0.4));
        let mut scene = Scene::new();
        let thing = Thing::Model(Arc::new(model), playing.into_iter().collect());
        scene.add(thing, Place::ORIGIN);
        scene.set_environment(Some(Environment::studio()), 1.0, 0.0);
        let camera = Camera::showing(&scene.bounds(), vec3(-0.4, -0.35, -1.0), 35.0);
        let mut view = View::new(320, 240, camera);
        view.quality = Quality::LOW;
        painter.paint(&mut scene, &view).bytes().to_vec()
    };
    let (mut count, mut others) = (0, 0);
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        let unpacked = path.with_extension("unpacked.glb");
        if !unpacked.exists() {
            continue;
        }
        let (own, other) = (paint(&path), paint(&unpacked));
        let pixels = own.chunks(4).zip(other.chunks(4));
        let far = pixels.filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 8));
        let far = far.count();
        // The two may round halves to different sides.
        assert!(
            far <= own.len() / 4 / 1000,
            "{}: {far} pixels",
            path.display()
        );
        count += 1;
        others += usize::from(own != other);
    }
    println!("{count} models, {others} of them not the same to the byte");
}
