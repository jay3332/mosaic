//! The functions of `programs.mos` with the shaders that `mosaic_shader` makes of them.

use mosaic_shader::{Number, OnStop, Pixel};

use super::programs::{BLUE, FUNCTIONS, Function, Pictures};
use super::shader;

/// The functions of `FUNCTIONS`, and their shaders.
pub fn functions() -> (Vec<Function>, Vec<Pixel>) {
    let program = shader::effect::with_layer(include_str!("../programs.mos"));
    let mut pixels = Vec::new();
    let all = FUNCTIONS.iter().enumerate().map(|(i, (name, reference))| {
        let func = shader::find(&program, name);
        let pixel = Pixel::new(&program, func, OnStop::Magenta).expect("it is one");
        let values = [Number::Int(BLUE.into()), Number::Int(200)];
        let values = pixel
            .values(&values[..pixel.inputs.len() - pixel.pictures])
            .expect("they fit");
        let function = Function {
            key: i as u64 + 1,
            glsl: pixel.glsl.clone(),
            metal: pixel.metal.clone(),
            spirv: mosaic_spirv::pixel([&pixel.glsl[0], &pixel.glsl[1]]).expect("it is right"),
            is_effect: pixel.is_effect,
            values,
            reference: *reference,
            pictures: Pictures::of(&pixel.glsl[1]),
        };
        pixels.push(pixel);
        function
    });
    (all.collect(), pixels)
}
