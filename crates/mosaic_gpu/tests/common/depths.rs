//! Passes that only have distances. Tests and browsers use this.

use mosaic_gpu::device::{
    Cull, Depth, Draw, Filter, Format, Mix, Pass, PipelineInfo, Primitive, Shader, Spirv,
    TextureInfo,
};
use mosaic_gpu::{Device, Load, Target};
use mosaic_paint::IRect;

const SIZE: u32 = 32;

/// A slope, and something flat that covers the upper left quarter. With `u[0].x` it only shows a texture.
const SHAPES: Shader = Shader {
    glsl: [
        concat!("#define GL\n", include_str!("../shaders/shapes.vert")),
        include_str!("../shaders/shapes.frag"),
    ],
    spirv: Spirv::None,
    metal: &["
         vertex float4 vertex_main(uint i [[vertex_id]], uint copy [[instance_id]],
                                   constant Numbers& n [[buffer(0)]]) {
             float2 p = float2(i & 1, i >> 1);
             float z = copy == 0 ? p.x * 1.2 - 0.4 + p.y * 0.3 : 0.2;
             if (copy != 0) p = p * 0.5;
             if (n.u[0].x != 0.0) z = 0.0;
             float4 at = n.place(p * 32.0);
             at.z = z * 0.5 + 0.5;
             return at;
         }
         fragment float4 fragment_main(float4 at [[position]], constant Numbers& n [[buffer(0)]],
                                       texture2d<float> t0 [[texture(0)]]) {
             return n.u[0].x != 0.0 ? t0.read(uint2(at.xy)) : float4(1.0);
         }"],
};

/// The same distances have to be there with colors and without, and what was painted before must not be disturbed.
pub fn compare(d: &mut dyn Device) {
    let all = IRect::new(0, 0, SIZE as i32, SIZE as i32);
    let [before, shown] = [(); 2].map(|()| d.texture(&TextureInfo::new(SIZE, SIZE, Format::Rgba8)));
    let mut seen = Vec::new();
    for format in [Some(Format::Rgba8), None, None] {
        let depth = d.texture(&TextureInfo {
            filter: Filter::Nearest,
            ..TextureInfo::new(SIZE, SIZE, Format::Depth)
        });
        let mut pipeline = |format: Option<Format>, depth, mix| {
            let info = PipelineInfo {
                shader: Shader {
                    // Without colors, nothing has to compute them.
                    spirv: Spirv::Packed(
                        include_bytes!("../shaders/packed.spv"),
                        8,
                        format.map(|_| 9),
                    ),
                    ..SHAPES
                },
                layouts: &[],
                primitive: Primitive::Strip,
                mix,
                depth,
                cull: Cull::None,
                format,
                samples: 1,
            };
            d.pipeline(&info).unwrap()
        };
        // How colors combine means nothing without them.
        let paints = pipeline(format, Depth::Nearer, Mix::Over);
        let shows = pipeline(Some(Format::Rgba8), Depth::Ignore, Mix::Replace);
        let color = |texture, load| Pass {
            target: Some(Target::Texture(texture)),
            depth: None,
            resolve: None,
            load,
            area: all,
        };
        let draw = Draw {
            pipeline: paints,
            uniforms: &[[0.0; 4]],
            textures: &[],
            buffers: &[],
            indices: None,
            clip: all,
            count: 4,
            instances: 2,
        };
        d.begin(&color(before, Load::Clear([0.0, 0.0, 1.0, 1.0])));
        d.end();
        d.begin(&Pass {
            target: format.map(|_| Target::Texture(before)),
            depth: Some(depth),
            ..color(before, Load::Clear([1.0, 0.0, 0.0, 1.0]))
        });
        d.draw(&draw);
        d.end();
        if format.is_none() {
            let pixels = d.read(Target::Texture(before), all);
            assert!(pixels.iter().all(|&p| p == 0xffff_0000));
        }
        d.begin(&color(shown, Load::Discard));
        d.draw(&Draw {
            pipeline: shows,
            uniforms: &[[1.0; 4]],
            textures: &[Some(depth)],
            instances: 1,
            ..draw
        });
        d.end();
        let pixels = d.read(Target::Texture(shown), all);
        seen.push(pixels.iter().map(|p| p & 255).collect::<Vec<_>>());
        d.free_pipeline(paints);
        d.free_pipeline(shows);
        d.free_texture(depth);
    }
    d.free_texture(before);
    d.free_texture(shown);
    // -0.4 to 1.1 on the slope, of which what is beyond 1 is cut off, and 0.2 in the corner where the slope is behind that.
    let level = |x: f32, y: f32| {
        let slope = (x * 1.2 - 0.4 + y * 0.3).min(1.0);
        let z = if x < 0.5 && y < 0.5 {
            slope.min(0.2)
        } else {
            slope
        };
        ((z * 0.5 + 0.5) * 255.0).round()
    };
    for (i, &found) in seen[0].iter().enumerate() {
        let [x, y] = [i as u32 % SIZE, i as u32 / SIZE].map(|v| (v as f32 + 0.5) / SIZE as f32);
        let right = level(x, y);
        assert!(
            (found as f32 - right).abs() <= 1.0,
            "{x} {y}: {found}, not {right}"
        );
    }
    assert!(seen[0] == seen[1] && seen[1] == seen[2]);
    assert_eq!(d.check(), None);
}
