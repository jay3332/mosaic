//! Paints a model into a PNG file: `model file.glb out.png [clip] [seconds] [degrees]`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use mosaic_3d::{
    Background, Camera, Environment, Light, Model, Painter, Place, Playing, Scene, Thing, Turn,
    View, vec3,
};

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(from), Some(to)) = (args.next(), args.next()) else {
        eprintln!("usage: model file.glb out.png [clip] [seconds] [degrees]");
        std::process::exit(1);
    };
    let mut numbers = args.map(|a| a.parse::<f32>().expect("a number"));
    let (clip, time) = (numbers.next(), numbers.next().unwrap_or(0.0));
    let degrees = numbers.next().unwrap_or(0.0);

    let folder = Path::new(&from)
        .parent()
        .map_or(PathBuf::new(), Path::to_owned);
    let start = Instant::now();
    let bytes = std::fs::read(&from).expect("the file");
    let model = match Model::from_gltf(&bytes, |name| std::fs::read(folder.join(name)).ok()) {
        Ok(model) => Arc::new(model),
        Err(reason) => {
            eprintln!("{from}: {reason}");
            std::process::exit(1);
        }
    };
    let read = start.elapsed();
    let has_light = model.nodes().iter().any(|n| n.light.is_some());
    let playing = clip.map(|c| Playing::new(c as usize, time));
    let clips: Vec<_> = model
        .clips()
        .iter()
        .map(|c| (&c.name, c.length()))
        .collect();
    println!(
        "{from}: {} nodes, clips {clips:?}, read in {read:.1?}",
        model.nodes().len()
    );

    let mut scene = Scene::new();
    let turned = Place::ORIGIN.turned(Turn::y(degrees));
    scene.add(
        Thing::Model(model, playing.into_iter().collect::<Vec<_>>().into()),
        turned,
    );
    let strength = if has_light { 0.2 } else { 1.0 };
    scene.set_environment(Some(Environment::studio()), strength, 0.0);
    if !has_light {
        scene.add(Light::sun(vec3(-0.4, -1.0, -0.6), 1.5), Place::ORIGIN);
    }
    let camera = Camera::showing(&scene.bounds(), vec3(0.0, -0.25, -1.0), 35.0);
    let mut view = View::new(640, 480, camera);
    view.background = Background::Color([0.8, 0.8, 0.82, 1.0]);
    let mut painter = Painter::new();
    let start = Instant::now();
    let picture = painter.paint(&mut scene, &view);
    println!("painted in {:.1?}", start.elapsed());
    let file = mosaic_image::encode_png(&mosaic_image::Pixels {
        width: picture.width(),
        height: picture.height(),
        data: picture.bytes().to_vec(),
    });
    std::fs::write(to, file.expect("a picture")).expect("a place for the picture");
}
