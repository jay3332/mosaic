//! Models that were made to do harm, or that few programs write: small files that would take forever or all memory, and
//! what the specification says about rare things.
#![cfg(feature = "gltf")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use mosaic_3d::{
    Camera, Error, Light, Material, Mesh, Model, Painter, Place, Quality, Ray, Scene, Thing, Vec3,
    View, vec3,
};

/// Reads a text, whose buffer 0 has these numbers.
fn read(json: &str, numbers: &[f32]) -> Result<Model, Error> {
    let bytes: Vec<u8> = numbers.iter().flat_map(|v| v.to_le_bytes()).collect();
    Model::from_gltf(complete(json).as_bytes(), |_| Some(bytes.clone()))
}

/// Adds the version, which every file has to say.
fn complete(json: &str) -> String {
    json.replacen('{', r#"{"asset":{"version":"2.0"},"#, 1)
}

/// A triangle in the plane of X and Y.
const TRIANGLE: [f32; 9] = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];

/// A file whose list 0 is [`TRIANGLE`]. `more` are other lists, and what is in all other lists of numbers isn't in the
/// file, so it is 0.
fn file(more: &str, rest: &str) -> String {
    format!(
        r#"{{"buffers":[{{"uri":"a"}}],"bufferViews":[{{"buffer":0,"byteLength":36}}],
        "accessors":[{{"bufferView":0,"componentType":5126,"type":"VEC3","count":3}}{more}],{rest}}}"#
    )
}

fn times(text: &str, count: usize) -> String {
    vec![text; count].join(",")
}

/// Fails if something takes so long that it doesn't grow with the size of the file any more.
fn quickly<T>(what: &str, run: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = run();
    let took = start.elapsed();
    assert!(took < Duration::from_secs(8), "{what} took {took:.1?}");
    out
}

#[test]
fn time_grows_with_the_file() {
    // Every node looked through all nodes of the scene.
    let count = 300_000;
    let all: Vec<String> = (0..count).map(|i| i.to_string()).collect();
    let nodes = format!(
        r#"{{"nodes":[{}],"scenes":[{{"nodes":[{}]}}]}}"#,
        times("{}", count),
        all.join(",")
    );
    let model = quickly("a wide scene", || read(&nodes, &[]));
    assert_eq!(model.unwrap().nodes().len(), count);

    // Every node looked through all names of the file.
    let names = times(r#""":0"#, 300_000);
    let nodes = times(r#"{"mesh":0}"#, 60_000);
    let many = format!(r#"{{{names},"meshes":[{{"primitives":[]}}],"nodes":[{nodes}]}}"#);
    let error = quickly("many names", || read(&many, &[])).unwrap_err();
    assert_eq!(error.to_string(), "damaged: an object has too many names");
    // But nobody looks at these.
    let extras = format!(
        r#"{{"extras":{{{names}}},"extensions":{{"OTHER_one":{{{names}}}}},"nodes":[{{}}]}}"#
    );
    assert_eq!(read(&extras, &[]).unwrap().nodes().len(), 1);

    // Every material computed the average of the picture anew.
    let picture = mosaic_image::encode_png(&mosaic_image::Pixels {
        width: 2048,
        height: 2048,
        data: [128, 128, 128, 255].repeat(2048 * 2048),
    })
    .unwrap();
    let coat = r#"{"extensions":{"KHR_materials_clearcoat":{"clearcoatFactor":1,"clearcoatTexture":{"index":0}}}}"#;
    let primitives: Vec<String> = (0..20_000)
        .map(|i| format!(r#"{{"attributes":{{}},"material":{i}}}"#))
        .collect();
    let many = format!(
        r#"{{"images":[{{"uri":"a"}}],"textures":[{{"source":0}}],"materials":[{}],
        "meshes":[{{"primitives":[{}]}}],"nodes":[{{"mesh":0}}]}}"#,
        times(coat, 20_000),
        primitives.join(",")
    );
    let model = quickly("many materials", || {
        Model::from_gltf(complete(&many).as_bytes(), |_| Some(picture.clone()))
    });
    let model = model.unwrap();
    let material = &model.nodes()[0].parts[19_999].1;
    assert!((material.coat - 0.502).abs() < 1e-3, "{}", material.coat);
}

/// A file of version 1 has other lists, and one that is something else has none of them, so both seemed to be empty models.
#[test]
fn other_versions() {
    let read = |asset: &str| {
        let json = format!(r#"{{"asset":{asset},"nodes":[{{}}]}}"#);
        let model = Model::from_gltf(json.as_bytes(), |_| None);
        model.map(|m| m.nodes().len()).map_err(|e| e.to_string())
    };
    for asset in [
        r#"{"version":"2.0"}"#,
        r#"{"version":"2.1"}"#,
        r#"{"version":"3.0","minVersion":"2.0"}"#,
    ] {
        assert_eq!(read(asset), Ok(1), "{asset}");
    }
    let error = Err("not supported: versions of glTF other than 2".to_owned());
    for asset in [
        r#"{"version":"1.0"}"#,
        r#"{"version":"20.0"}"#,
        r#"{"version":"4.0","minVersion":"3.0"}"#,
    ] {
        assert_eq!(read(asset), error, "{asset}");
    }
    let error = Err("damaged: the file isn't glTF".to_owned());
    for asset in ["{}", "[]", r#"{"version":2}"#] {
        assert_eq!(read(asset), error, "{asset}");
    }
}

#[test]
fn small_files_that_ask_for_much() {
    let error = |json: &str| {
        let result = quickly("a small file", || read(json, &TRIANGLE));
        result.map(|m| m.nodes().len()).map_err(|e| e.to_string())
    };
    let large = Err("too large: a model".to_owned());
    let zeros = |code: u32, kind: &str, count: usize| {
        format!(r#",{{"componentType":{code},"type":"{kind}","count":{count}}}"#)
    };
    // Three positions, but without normals every corner is a vertex of its own.
    let indices = zeros(5125, "SCALAR", 16_000_000);
    let flat = file(
        &indices,
        r#""meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"nodes":[{"mesh":0}]"#,
    );
    assert_eq!(error(&flat), large);
    // And so are those of all forms.
    let forms = times(r#"{"POSITION":0}"#, 1000);
    let flat = file(
        &zeros(5125, "SCALAR", 60_000),
        &format!(
            r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"targets":[{forms}]}}]}}],"nodes":[{{"mesh":0}}]"#
        ),
    );
    assert_eq!(error(&flat), large);
    // Every node has a list of all meshes.
    let parts = format!(
        r#"{{"meshes":[{{"primitives":[{}]}}],"nodes":[{}]}}"#,
        times(r#"{"attributes":{}}"#, 10_000),
        times(r#"{"mesh":0}"#, 10_000)
    );
    assert_eq!(error(&parts), large);
    // Every node bends the mesh for itself, and looked through all of it before.
    let lists = [
        zeros(5126, "VEC3", 200_000),
        zeros(5121, "VEC4", 200_000),
        zeros(5126, "VEC4", 200_000),
    ];
    let skinned = |nodes: usize| {
        file(
            &lists.concat(),
            &format!(
                r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":1,"NORMAL":1,"JOINTS_0":2,"WEIGHTS_0":3}}}}]}}],
                "skins":[{{"joints":[0]}}],"nodes":[{}]"#,
                times(r#"{"mesh":0,"skin":0}"#, nodes)
            ),
        )
    };
    assert_eq!(error(&skinned(30_000)), large);
    assert_eq!(error(&skinned(20)), Ok(20));
    // Short lists take much more memory than text.
    let lists = format!(r#"{{"extras":[{}]}}"#, times("[0]", 6_000_000));
    assert_eq!(error(&lists), large);
}

/// Shadows are painted in several goes then, and those of the first one have to stay.
#[test]
fn many_things_in_many_lights() {
    let model = file(
        r#",{"componentType":5126,"type":"VEC3","count":40000}"#,
        r#""meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "nodes":[{"mesh":0,"extensions":{"EXT_mesh_gpu_instancing":{"attributes":{"TRANSLATION":1}}}}]"#,
    );
    let model = Arc::new(read(&model, &TRIANGLE).unwrap());
    let mut scene = Scene::new();
    scene.add(model, Place::ORIGIN);
    let wall = (
        Arc::new(Mesh::panel(6.0, 6.0)),
        Arc::new(Material::new(0xff_ffff)),
    );
    scene.add(wall, vec3(0.0, 0.0, -1.0));
    let camera = Camera::looking(vec3(-3.0, 0.3, 5.0), vec3(0.3, 0.3, -1.0));
    let mut view = View::new(32, 32, camera);
    view.quality = Quality::LOW;
    let mut painter = Painter::new();
    scene.add(Light::point(9.0), vec3(0.3, 0.3, 1.0));
    // The wall is white, with a black triangle on it, which has fewer texels if more shadows share them.
    let black = |picture: mosaic_paint::Pixmap| {
        let pixels = picture.bytes().chunks(4);
        pixels.filter(|p| p[0] == 0 && p[3] == 255).count()
    };
    let one = black(painter.paint(&mut scene, &view));
    assert!(one > 20 && one < 200, "{one}");
    for _ in 0..200 {
        scene.add(Light::point(1e-9), vec3(0.3, 0.3, 1.0));
    }
    let many = quickly("many lights", || black(painter.paint(&mut scene, &view)));
    assert!(many > one / 2, "{one} {many}");
}

/// One or two corners are no triangle, and no reason to make triangles of everything that is there.
#[test]
fn corners_without_triangles() {
    for mode in [4, 5, 6] {
        for corners in [1, 2] {
            for count in [4, 3000] {
                let model = file(
                    &format!(
                        r#",{{"componentType":5126,"type":"VEC3","count":{count}}},{{"componentType":5125,"type":"SCALAR","count":{corners}}}"#
                    ),
                    &format!(
                        r#""meshes":[{{"primitives":[{{"attributes":{{"POSITION":1}},"indices":2,"mode":{mode}}}]}}],"nodes":[{{"mesh":0}}]"#
                    ),
                );
                let model = read(&model, &TRIANGLE).unwrap();
                let triangles = model.nodes()[0].parts[0].0.triangles();
                assert_eq!(triangles, 0, "mode {mode}, {corners} of {count}");
            }
        }
    }
}

/// A file of less than 1 kB, with 30,000 large things that can be seen through and are before each other, would take half a
/// minute. Whoever paints it can say when that is enough, wherever the painter is then.
#[test]
fn pictures_that_would_take_forever() {
    let model = file(
        r#",{"componentType":5126,"type":"VEC3","count":30000}"#,
        r#""materials":[{"alphaMode":"BLEND","doubleSided":true}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"material":0}]}],
        "nodes":[{"mesh":0,"extensions":{"EXT_mesh_gpu_instancing":{"attributes":{"TRANSLATION":1}}}}]"#,
    );
    assert!(model.len() < 1000);
    let model = Arc::new(read(&model, &TRIANGLE).unwrap());
    let mut scene = Scene::new();
    // All of the picture is in it.
    scene.add(model, Place::at(-15.0, -15.0, 0.0).scaled(60.0));
    for i in 0..4 {
        scene.add(Light::point(9.0), vec3(i as f32, 0.0, 9.0));
    }
    let camera = Camera::looking(vec3(0.0, 0.0, 5.0), Vec3::ZERO);
    let view = View::new(320, 240, camera);
    let mut painter = Painter::new();
    for after in [0, 1, 20, 300, 2000] {
        let until = Duration::from_millis(after);
        let start = Instant::now();
        let picture = quickly("a picture that was stopped", || {
            painter.paint_until(&mut scene, &view, 2, &|| start.elapsed() > until)
        });
        assert!(picture.is_none());
        let late = start.elapsed().saturating_sub(until);
        println!("stopped {late:.1?} after {until:?}");
    }
}

fn ahead(x: f32, y: f32, z: f32) -> Ray {
    Ray {
        from: vec3(x, y, z * 10.0),
        to: vec3(0.0, 0.0, -z),
    }
}

/// "The winding order of the instantiated mesh primitive is defined by the determinant of the global transform of [...] the
/// lowest common ancestor node of the skin's joint nodes": the front of a mirrored skeleton stays the front.
#[test]
fn mirrored_skeletons() {
    let numbers = [&TRIANGLE[..], &[1.0, 0.0, 0.0, 0.0].repeat(3)].concat();
    let skinned = |skin: &str, scale: &str| {
        let json = format!(
            r#"{{"buffers":[{{"uri":"a"}}],"bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":48}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"type":"VEC3","count":3}},
                {{"bufferView":1,"componentType":5126,"type":"VEC4","count":3}},
                {{"componentType":5121,"type":"VEC4","count":3}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0,"WEIGHTS_0":1,"JOINTS_0":2}}}}]}}],
            "skins":[{{{skin}}}],
            "nodes":[{{"mesh":0,"skin":0}},{{"scale":[{scale}],"children":[2]}},{{"children":[3,4]}},{{}},{{}}]}}"#
        );
        let mut scene = Scene::new();
        let model = Arc::new(read(&json, &numbers).unwrap());
        scene.add(Thing::from(model), Place::ORIGIN);
        scene
    };
    let front = |scene: &mut Scene, x: f32| {
        let normal = |z: f32| scene.hit(&ahead(x, 0.3, z)).map(|h| h.normal);
        [1.0, -1.0].map(normal)
    };
    let whole = [Some(Vec3::Z), None];
    assert_eq!(
        front(&mut skinned(r#""joints":[3,4]"#, "1,1,1"), 0.3),
        whole
    );
    assert_eq!(
        front(&mut skinned(r#""joints":[3,4]"#, "-1,1,1"), -0.3),
        whole
    );
    assert_eq!(
        front(&mut skinned(r#""joints":[3],"skeleton":1"#, "-1,1,1"), -0.3),
        whole
    );
    // Mirrored twice, by the bones and by the scene.
    let mut scene = skinned(r#""joints":[3,4]"#, "-1,1,1");
    let id = scene.hit(&ahead(-0.3, 0.3, 1.0)).unwrap().object;
    let mirror = Place {
        scale: vec3(-1.0, 1.0, 1.0),
        ..Place::ORIGIN
    };
    scene.set_place(id, mirror);
    assert_eq!(front(&mut scene, 0.3), whole);
    // It is also painted from this side only.
    let painted = |z: f32| {
        let camera = Camera::looking(vec3(-0.3, 0.3, 3.0 * z), vec3(-0.3, 0.3, 0.0));
        let mut view = View::new(9, 9, camera);
        view.quality = Quality::LOW;
        let mut scene = skinned(r#""joints":[3,4]"#, "-1,1,1");
        let picture = Painter::new().paint(&mut scene, &view);
        picture.bytes()[4 * (4 * 9 + 4) + 3]
    };
    assert_eq!((painted(1.0), painted(-1.0)), (255, 0));
}

#[test]
fn materials_and_tangents() {
    let numbers = [
        &TRIANGLE[..],
        &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0],
        // Tangents that nobody asked for.
        &[0.0, 0.0, 1.0, 1.0].repeat(3),
    ]
    .concat();
    let json = r#"{"buffers":[{"uri":"a"}],"bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24},{"buffer":0,"byteOffset":60,"byteLength":48}],
        "accessors":[{"bufferView":0,"componentType":5126,"type":"VEC3","count":3},{"bufferView":1,"componentType":5126,"type":"VEC2","count":3},
            {"bufferView":2,"componentType":5126,"type":"VEC4","count":3}],
        "materials":[{"emissiveFactor":[1,1,1],"extensions":{"KHR_materials_unlit":{}}}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1,"TANGENT":2},"material":0}]}],"nodes":[{"mesh":0}]}"#;
    let model = read(json, &numbers).unwrap();
    let (mesh, material) = &model.nodes()[0].parts[0];
    // "Color is calculated as: color = <baseColorTerm>".
    assert!(material.plain);
    assert_eq!(material.glow, Vec3::ZERO);
    // "When normals are not specified, the mesh primitive has implicit flat normals. The provided tangents are ignored."
    assert_eq!(mesh.vertices()[0].normal, Vec3::Z);
    assert_eq!(mesh.vertices()[0].tangent[..3], [1.0, 0.0, 0.0]);
}

/// The specification gives all of these a largest value, and formulas rely on it.
#[test]
fn numbers_that_are_too_large() {
    let material = r#"{"normalTexture":{"index":0},"occlusionTexture":{"index":0,"strength":2},
        "extensions":{"KHR_materials_clearcoat":{"clearcoatFactor":3,"clearcoatRoughnessFactor":-1}}}"#;
    let model = format!(
        r#"{{"images":[{{"uri":"a"}}],"textures":[{{"source":0}}],"materials":[{material}],
        "meshes":[{{"primitives":[{{"attributes":{{}},"material":0}}]}}],"nodes":[{{"mesh":0}}]}}"#
    );
    let picture = mosaic_image::encode_png(&mosaic_image::Pixels {
        width: 1,
        height: 1,
        data: vec![128, 128, 255, 255],
    });
    let picture = picture.unwrap();
    let model = Model::from_gltf(complete(&model).as_bytes(), |_| Some(picture.clone())).unwrap();
    let material = &model.nodes()[0].parts[0].1;
    let is = [material.occlusion, material.coat, material.coat_roughness];
    assert_eq!(is, [1.0, 1.0, 0.0]);
}
