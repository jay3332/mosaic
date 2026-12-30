//! What painting doesn't use but shaders and 3D views will: distances, several samples per pixel, smaller versions of
//! textures, large numbers, and indices.

#[allow(dead_code)]
mod common;
#[path = "common/depths.rs"]
mod depths;
#[path = "common/textures.rs"]
mod textures;

use mosaic_gpu::device::{
    Attribute, BufferKind, Cull, Depth, Draw, Edge, Filter, Format, Layout, Mix, Pass,
    PipelineInfo, Primitive, Shader, Spirv, TextureInfo,
};
use mosaic_gpu::{Device, Load, Target};
use mosaic_paint::IRect;

const SIZE: u32 = 64;
const ALL: IRect = IRect {
    left: 0,
    top: 0,
    right: SIZE as i32,
    bottom: SIZE as i32,
};

/// The shaders of these tests as `ci/spirv.py` has packed them, and which of them these are.
const fn words(vertices: usize, pixels: usize) -> Spirv<'static> {
    Spirv::Packed(include_bytes!("shaders/packed.spv"), vertices, Some(pixels))
}

/// x, y and z go from -1 to 1. Up is up, and small z is near.
const SPACE: Shader = Shader {
    glsl: [
        concat!("#define GL\n", include_str!("shaders/space.vert")),
        include_str!("shaders/space.frag"),
    ],
    metal: &[SPACE_METAL],
    spirv: words(0, 1),
};

const SPACE_METAL: &str = "
     struct In {
         float3 at [[attribute(0)]];
         float4 color [[attribute(1)]];
         float2 offset [[attribute(2)]];
     };
     struct Out { float4 position [[position]]; float4 tint; };
     vertex Out vertex_main(In in [[stage_in]]) {
         float3 p = in.at + float3(in.offset, 0.0);
         return { float4(p.xy, p.z * 0.5 + 0.5, 1.0), in.color };
     }
     fragment float4 fragment_main(Out in [[stage_in]], constant Numbers& n [[buffer(0)]]) {
         return in.tint * n.u[0];
     }";

const FULL: Shader = Shader {
    glsl: [
        include_str!("shaders/full.vert"),
        include_str!("shaders/full.frag"),
    ],
    metal: &[FULL_METAL],
    spirv: words(2, 3),
};

const FULL_METAL: &str = "
     struct Out { float4 position [[position]]; float2 uv; };
     vertex Out vertex_main(uint i [[vertex_id]], constant Numbers& n [[buffer(0)]]) {
         float2 uv = float2(i & 1, i >> 1);
         return { n.place(uv * n.u[0].xy), uv };
     }
     fragment float4 fragment_main(
         Out in [[stage_in]],
         constant Numbers& n [[buffer(0)]],
         texture2d<float> t [[texture(0)]],
         sampler s [[sampler(0)]]
     ) {
         return t.sample(s, in.uv * n.u[0].z) * n.u[0].w;
     }";

/// White if the third number is negative, also if it is a zero.
const SIGN: Shader = Shader {
    glsl: [FULL.glsl[0], include_str!("shaders/sign.frag")],
    metal: &[SIGN_METAL],
    spirv: words(4, 5),
};

const SIGN_METAL: &str = "
     struct Out { float4 position [[position]]; };
     vertex Out vertex_main(uint i [[vertex_id]], constant Numbers& n [[buffer(0)]]) {
         return { n.place(float2(i & 1, i >> 1) * n.u[0].xy) };
     }
     fragment float4 fragment_main(Out in [[stage_in]], constant Numbers& n [[buffer(0)]]) {
         return float4(as_type<int>(n.u[0].z) < 0);
     }";

fn bytes(numbers: &[f32]) -> Vec<u8> {
    numbers.iter().flat_map(|n| n.to_ne_bytes()).collect()
}

fn info(format: Format, samples: u32) -> TextureInfo {
    TextureInfo {
        samples,
        ..TextureInfo::new(SIZE, SIZE, format)
    }
}

/// Paints a texture all over a target, with some factors.
fn cover(d: &mut dyn Device, from: mosaic_gpu::device::Texture, to: Target, u: [f32; 4]) {
    cover_with(d, from, to, u, Mix::Replace);
}

fn cover_with(
    d: &mut dyn Device,
    from: mosaic_gpu::device::Texture,
    to: Target,
    u: [f32; 4],
    mix: Mix,
) {
    let pipeline = d
        .pipeline(&PipelineInfo {
            shader: FULL,
            layouts: &[],
            primitive: Primitive::Strip,
            mix,
            depth: Depth::Ignore,
            cull: Cull::None,
            format: Some(Format::Rgba8),
            samples: 1,
        })
        .unwrap();
    d.begin(&Pass {
        target: Some(to),
        depth: None,
        resolve: None,
        load: Load::Keep,
        area: ALL,
    });
    d.draw(&Draw {
        pipeline,
        uniforms: &[u],
        textures: &[Some(from)],
        buffers: &[],
        indices: None,
        clip: ALL,
        count: 4,
        instances: 1,
    });
    d.end();
    d.free_pipeline(pipeline);
}

#[test]
fn shapes_in_space() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let samples = d.info().max_samples.min(4);
        assert!(samples == 4, "every driver has these");
        // Two triangles, of which the second is behind the first, and one that shows its back.
        let (near, far, back) = (
            [1.0, 0.0, 0.0, 1.0],
            [0.0, 1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0, 1.0],
        );
        let mut vertices = Vec::new();
        for (x, y, z, c) in [
            (-0.8, -0.8, -0.5, near),
            (0.4, -0.8, -0.5, near),
            (-0.8, 0.6, -0.5, near),
            (-0.9, -0.9, 0.5, far),
            (0.8, -0.9, 0.5, far),
            (-0.9, 0.9, 0.5, far),
            (-1.0, -1.0, -0.9, back),
            (-1.0, 1.0, -0.9, back),
            (1.0, -1.0, -0.9, back),
        ] {
            vertices.extend([x, y, z]);
            vertices.extend(c);
        }
        let vertices = bytes(&vertices);
        let vertex = d.buffer(BufferKind::Vertices, vertices.len() as u32);
        d.write_buffer(vertex, 0, &vertices);
        // The second one is a bit to the right, and mostly outside of what may be painted.
        let offsets = bytes(&[9.0, 9.0, 0.0, 0.0, 0.05, 0.0]);
        let offset = d.buffer(BufferKind::Vertices, offsets.len() as u32);
        d.write_buffer(offset, 0, &offsets);
        let short: Vec<u8> = (0..9_u16).flat_map(u16::to_ne_bytes).collect();
        let long: Vec<u8> = [7_u32, 7, 0, 1, 2, 3, 4, 5, 6, 7, 8]
            .into_iter()
            .flat_map(u32::to_ne_bytes)
            .collect();
        for (index, wide) in [(short, false), (long, true)] {
            let indices = d.buffer(BufferKind::Indices, index.len() as u32);
            d.write_buffer(indices, 0, &index);
            let color = d.texture(&info(Format::Rgba8, samples));
            let depth = d.texture(&info(Format::Depth, samples));
            let result = d.texture(&info(Format::Rgba8, 1));
            let pipeline = d
                .pipeline(&PipelineInfo {
                    shader: SPACE,
                    layouts: &[
                        Layout {
                            stride: 28,
                            instances: false,
                            attributes: &[(Attribute::Float(3), 0), (Attribute::Float(4), 12)],
                        },
                        Layout {
                            stride: 8,
                            instances: true,
                            attributes: &[(Attribute::Float(2), 0)],
                        },
                    ],
                    primitive: Primitive::Triangles,
                    mix: Mix::Over,
                    depth: Depth::Nearer,
                    cull: Cull::Back,
                    format: Some(Format::Rgba8),
                    samples,
                })
                .unwrap();
            d.begin(&Pass {
                target: Some(Target::Texture(color)),
                depth: Some(depth),
                resolve: Some(result),
                load: Load::Clear([0.0, 0.0, 0.0, 1.0]),
                area: ALL,
            });
            d.draw(&Draw {
                pipeline,
                uniforms: &[[1.0; 4]],
                textures: &[],
                buffers: &[(vertex, 0), (offset, 8)],
                indices: Some((indices, if wide { 8 } else { 0 }, wide)),
                clip: ALL,
                count: 9,
                instances: 2,
            });
            d.end();
            let pixels = d.read(Target::Texture(result), ALL);
            let at = |x: usize, y: usize| pixels[y * SIZE as usize + x];
            // The corner with the right angle is at the bottom left.
            assert_eq!(at(10, 50), 0xff00_00ff);
            // Only the second one is higher up.
            assert_eq!(at(5, 8), 0xff00_ff00);
            // Nothing is at the top right, and the back isn't visible at the lower edge.
            assert_eq!(at(60, 4), 0xff00_0000);
            assert_eq!(at(1, 63), 0xff00_0000);
            // Edges are soft.
            let soft = pixels.iter().filter(|p| {
                let green = **p >> 8 & 255;
                green > 20 && green < 235
            });
            assert!(soft.count() > 20);
            for texture in [color, depth, result] {
                d.free_texture(texture);
            }
            d.free_buffer(indices);
            d.free_pipeline(pipeline);
        }
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

#[test]
fn textures() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let shown = d.texture(&info(Format::Rgba8, 1));
        // Stripes that are thinner than pixels become gray.
        let stripes = d.texture(&TextureInfo {
            width: 256,
            height: 256,
            filter: Filter::Mipmaps,
            edges: [Edge::Repeat; 2],
            levels: 9,
            ..info(Format::Rgba8, 1)
        });
        let data: Vec<u8> = (0..256 * 256_u32)
            .flat_map(|i| [255 * (i % 2) as u8, 255 * (i % 2) as u8, 0, 255])
            .collect();
        d.write_texture(stripes, 0, IRect::new(0, 0, 256, 256), &data);
        d.make_mipmaps(stripes);
        let size = SIZE as f32;
        cover(d, stripes, Target::Texture(shown), [size, size, 3.0, 1.0]);
        for p in d.read(Target::Texture(shown), ALL) {
            let [r, g, b, a] = p.to_le_bytes();
            assert!(
                r.abs_diff(127) <= 2 && r == g && b == 0 && a == 255,
                "{p:08x}"
            );
        }
        // Numbers beyond 1 stay what they are.
        if d.info().float_targets {
            let large = d.texture(&info(Format::Rgba16f, 1));
            let load = Load::Clear([8.0, 4.0, 2.0, 8.0]);
            d.begin(&Pass {
                target: Some(Target::Texture(large)),
                depth: None,
                resolve: None,
                load,
                area: ALL,
            });
            d.end();
            let copy = d.texture(&info(Format::Rgba16f, 1));
            d.copy(Target::Texture(large), ALL, Target::Texture(copy), (0, 0));
            cover(d, copy, Target::Texture(shown), [size, size, 1.0, 0.125]);
            let pixels = d.read(Target::Texture(shown), ALL);
            // 63.75 and 127.5, which cards round in their own ways.
            for p in pixels {
                let [r, g, b, a] = p.to_le_bytes();
                let is_right = r == 255 && matches!(g, 127 | 128) && matches!(b, 63 | 64);
                assert!(is_right && a == 255, "{p:08x}");
            }
            d.free_texture(large);
            d.free_texture(copy);
        }
        // The upper left corner is the first pixel, in both directions.
        let corner = d.texture(&info(Format::Rgba8, 1));
        d.write_texture(corner, 0, ALL, &[0; 4 * (SIZE * SIZE) as usize]);
        d.write_texture(corner, 0, IRect::new(0, 0, 2, 1), &[255; 8]);
        let to = IRect::new(0, 0, 2, 1);
        d.copy(Target::Texture(corner), to, Target::Texture(shown), (5, 7));
        let pixels = d.read(Target::Texture(shown), IRect::new(5, 7, 3, 2));
        assert_eq!(pixels[..2], [u32::MAX; 2]);
        assert_ne!(pixels[2], u32::MAX);
        assert_ne!(pixels[3], u32::MAX);
        for texture in [stripes, shown, corner] {
            d.free_texture(texture);
        }
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

#[test]
fn ways_to_mix() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let shown = d.texture(&info(Format::Rgba8, 1));
        let texture = d.texture(&info(Format::Rgba8, 1));
        // The new color, the old one, and what comes out: red, green, blue and opacity.
        let (new, old) = ([51_u8, 102, 0, 102], [102_u8, 204, 153, 204]);
        for (mix, right) in [
            (Mix::Replace, new),
            (Mix::Over, [112, 224, 92, 224]),
            (Mix::Plus, [153, 255, 153, 255]),
            (Mix::Screen, [133, 224, 153, 224]),
            (Mix::Times, [20, 82, 0, 224]),
        ] {
            for (to, color) in [(shown, old), (texture, new)] {
                let all: Vec<u8> = (0..SIZE * SIZE).flat_map(|_| color).collect();
                d.write_texture(to, 0, ALL, &all);
            }
            cover_with(
                d,
                texture,
                Target::Texture(shown),
                [SIZE as f32, SIZE as f32, 1.0, 1.0],
                mix,
            );
            for p in d.read(Target::Texture(shown), ALL) {
                let near = p
                    .to_le_bytes()
                    .iter()
                    .zip(right)
                    .all(|(a, b)| a.abs_diff(b) <= 1);
                assert!(near, "{mix:?}: {:?} instead of {right:?}", p.to_le_bytes());
            }
        }
        d.free_texture(shown);
        d.free_texture(texture);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

/// Covers everything, from the right if `u[0].z` says so, in a color that tells which side is seen.
const SIDES: Shader = Shader {
    glsl: [
        include_str!("shaders/sides.vert"),
        include_str!("shaders/sides.frag"),
    ],
    spirv: words(6, 7),
    metal: &["
         vertex float4 vertex_main(uint i [[vertex_id]], constant Numbers& n [[buffer(0)]]) {
             float2 p = float2(i & 1, i >> 1);
             p.x = abs(n.u[0].z - p.x);
             return n.place(p * n.u[0].xy);
         }
         fragment float4 fragment_main(bool front [[front_facing]]) {
             return front ? float4(0.0, 1.0, 0.0, 1.0) : float4(1.0, 0.0, 0.0, 1.0);
         }"],
};

#[test]
fn shaders_know_which_side_is_seen() {
    // Each device is new, so that nothing was culled on it before.
    for from_right in [0.0, 1.0] {
        let Some(gpu) = common::gpu() else {
            return;
        };
        gpu.with_renderer(|r| {
            let d = r.device();
            let shown = d.texture(&info(Format::Rgba8, 1));
            let pipeline = d
                .pipeline(&PipelineInfo {
                    shader: SIDES,
                    layouts: &[],
                    primitive: Primitive::Strip,
                    mix: Mix::Replace,
                    depth: Depth::Ignore,
                    cull: Cull::None,
                    format: Some(Format::Rgba8),
                    samples: 1,
                })
                .unwrap();
            d.begin(&Pass {
                target: Some(Target::Texture(shown)),
                depth: None,
                resolve: None,
                load: Load::Discard,
                area: ALL,
            });
            d.draw(&Draw {
                pipeline,
                uniforms: &[[SIZE as f32, SIZE as f32, from_right, 0.0]],
                textures: &[],
                buffers: &[],
                indices: None,
                clip: ALL,
                count: 4,
                instances: 1,
            });
            d.end();
            // Upper left, upper right, lower left is clockwise, so that is a back.
            let right = if from_right == 1.0 {
                0xff00_ff00
            } else {
                0xff00_00ff
            };
            let pixels = d.read(Target::Texture(shown), ALL);
            assert!(pixels.iter().all(|&p| p == right), "{:08x}", pixels[0]);
            d.free_pipeline(pipeline);
            d.free_texture(shown);
            assert_eq!(d.check(), None);
        })
        .unwrap();
    }
}

#[test]
fn edges_of_textures() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let shown = d.texture(&info(Format::Rgba8, 1));
        let colors = [0xff00_00ff_u32, 0xff00_ff00, 0xffff_0000, 0xffff_ffff];
        let data: Vec<u8> = colors.iter().flat_map(|c| c.to_le_bytes()).collect();
        let all = [Edge::Hold, Edge::Repeat, Edge::Mirror];
        for edges in all.iter().flat_map(|&a| all.map(|b| [a, b])) {
            let texture = d.texture(&TextureInfo {
                width: 2,
                height: 2,
                filter: Filter::Nearest,
                edges,
                ..info(Format::Rgba8, 1)
            });
            d.write_texture(texture, 0, IRect::new(0, 0, 2, 2), &data);
            // Four times the texture in both directions, so that each of its pixels covers 8.
            let size = SIZE as f32;
            cover(d, texture, Target::Texture(shown), [size, size, 4.0, 1.0]);
            let place = |edge: Edge, i: usize| match edge {
                Edge::Hold => i.min(1),
                Edge::Repeat => i % 2,
                Edge::Mirror => [0, 1, 1, 0][i % 4],
            };
            let pixels = d.read(Target::Texture(shown), ALL);
            for (i, p) in pixels.into_iter().enumerate() {
                let (x, y) = (i % SIZE as usize / 8, i / SIZE as usize / 8);
                let is = place(edges[1], y) * 2 + place(edges[0], x);
                assert_eq!(p, colors[is], "{edges:?} at {x}, {y}");
            }
            d.free_texture(texture);
        }
        d.free_texture(shown);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

#[test]
fn what_is_wrong_with_a_shader() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let error = r.device().pipeline(&PipelineInfo {
            shader: Shader {
                glsl: [
                    FULL.glsl[0],
                    "out vec4 result;\nvoid main() { result = nonsense; }",
                ],
                metal: &["fragment float4 fragment_main() { return nonsense; }"],
                spirv: Spirv::None,
            },
            layouts: &[],
            primitive: Primitive::Strip,
            mix: Mix::Replace,
            depth: Depth::Ignore,
            cull: Cull::None,
            format: Some(Format::Rgba8),
            samples: 1,
        });
        // The device for Vulkan doesn't read texts.
        let right = if common::is_vulkan() {
            "no words"
        } else {
            "nonsense"
        };
        assert!(error.is_err_and(|e| e.contains(right)));
    })
    .unwrap();
}

fn pass(target: mosaic_gpu::device::Texture, load: Load, area: IRect) -> Pass {
    Pass {
        target: Some(Target::Texture(target)),
        depth: None,
        resolve: None,
        load,
        area,
    }
}

const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const CORNER: IRect = IRect {
    left: 4,
    top: 4,
    right: 12,
    bottom: 12,
};

/// Whether pixels are one color within an area and another one around it.
fn assert_colors(pixels: &[u32], area: &IRect, inside: u32, outside: u32) {
    for (i, &pixel) in pixels.iter().enumerate() {
        let (x, y) = (i as i32 % SIZE as i32, i as i32 / SIZE as i32);
        let is_in = area.contains(&IRect::new(x, y, 1, 1));
        let wanted = if is_in { inside } else { outside };
        assert_eq!(pixel, wanted, "at {x}, {y}: {pixel:08x}");
    }
}

/// What a pass changes doesn't depend on those before and after it.
#[test]
fn clearing_all_before_a_part() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let t = d.texture(&info(Format::Rgba8, 1));
        for load in [Load::Clear(GREEN), Load::Keep] {
            d.begin(&pass(t, Load::Clear(RED), ALL));
            d.end();
            d.submit();
            d.begin(&pass(t, Load::Clear(BLUE), ALL));
            d.end();
            d.begin(&pass(t, load, CORNER));
            d.end();
            let inside = if load == Load::Keep {
                0xffff_0000
            } else {
                0xff00_ff00
            };
            let pixels = d.read(Target::Texture(t), ALL);
            assert_colors(&pixels, &CORNER, inside, 0xffff_0000);
        }
        d.free_texture(t);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

/// The average of the samples goes only where the pass was.
#[test]
fn resolving_a_part() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let many = d.texture(&info(Format::Rgba8, 4));
        let result = d.texture(&info(Format::Rgba8, 1));
        d.begin(&pass(result, Load::Clear(RED), ALL));
        d.end();
        d.begin(&pass(many, Load::Clear(BLUE), ALL));
        d.end();
        d.begin(&Pass {
            resolve: Some(result),
            ..pass(many, Load::Clear(GREEN), CORNER)
        });
        d.end();
        let pixels = d.read(Target::Texture(result), ALL);
        assert_colors(&pixels, &CORNER, 0xff00_ff00, 0xff00_00ff);
        // The samples are still there.
        d.begin(&Pass {
            resolve: Some(result),
            ..pass(many, Load::Keep, ALL)
        });
        d.end();
        let pixels = d.read(Target::Texture(result), ALL);
        assert_colors(&pixels, &CORNER, 0xff00_ff00, 0xffff_0000);
        d.free_texture(many);
        d.free_texture(result);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

/// Shadows and fog need the distances of an earlier pass.
#[test]
fn distances_can_be_looked_at() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let color = d.texture(&info(Format::Rgba8, 1));
        let depth = d.texture(&TextureInfo {
            filter: Filter::Nearest,
            ..info(Format::Depth, 1)
        });
        let vertices: Vec<f32> = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .iter()
            .flat_map(|&(x, y)| [x, y, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0])
            .collect();
        let vertices = bytes(&vertices);
        let buffer = d.buffer(BufferKind::Vertices, vertices.len() as u32);
        d.write_buffer(buffer, 0, &vertices);
        let pipeline = d
            .pipeline(&PipelineInfo {
                shader: SPACE,
                layouts: &[Layout {
                    stride: 36,
                    instances: false,
                    attributes: &[
                        (Attribute::Float(3), 0),
                        (Attribute::Float(4), 12),
                        (Attribute::Float(2), 28),
                    ],
                }],
                primitive: Primitive::Strip,
                mix: Mix::Replace,
                depth: Depth::Nearer,
                cull: Cull::None,
                format: Some(Format::Rgba8),
                samples: 1,
            })
            .unwrap();
        d.begin(&Pass {
            depth: Some(depth),
            ..pass(color, Load::Clear(BLUE), ALL)
        });
        d.draw(&Draw {
            pipeline,
            uniforms: &[[1.0; 4]],
            textures: &[],
            buffers: &[(buffer, 0)],
            indices: None,
            clip: ALL,
            count: 4,
            instances: 1,
        });
        d.end();
        let size = SIZE as f32;
        cover(d, depth, Target::Texture(color), [size, size, 1.0, 1.0]);
        for p in d.read(Target::Texture(color), ALL) {
            assert!((p & 255).abs_diff(128) <= 1, "{p:08x}");
        }
        d.free_pipeline(pipeline);
        d.free_buffer(buffer);
        d.free_texture(color);
        d.free_texture(depth);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

#[test]
fn distances_without_colors() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| depths::compare(r.device())).unwrap();
}

/// As if they were pictures.
#[test]
fn textures_among_views() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    for (name, differences) in (0..).map_while(|i| textures::scene(&gpu, i)) {
        println!("{name}: {differences:?}");
        assert!(differences.iter().all(textures::is_good), "{name}");
    }
}

#[test]
fn masks_can_be_read() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let mask = d.texture(&info(Format::R8, 1));
        d.begin(&pass(mask, Load::Clear([0.0; 4]), ALL));
        d.end();
        d.begin(&pass(mask, Load::Clear(RED), CORNER));
        d.end();
        let pixels = d.read(Target::Texture(mask), ALL);
        assert_colors(&pixels, &CORNER, 0xff00_00ff, 0xff00_0000);
        d.free_texture(mask);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

#[test]
fn an_empty_buffer_is_harmless() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let buffer = d.buffer(BufferKind::Vertices, 0);
        d.write_buffer(buffer, 0, &[]);
        d.free_buffer(buffer);
        assert!(!d.is_lost());
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

/// Metal ends the program if it is asked for one of these, and with Vulkan anything may happen. OpenGL refuses them itself.
#[test]
fn impossible_textures_are_refused() {
    let is_asked = cfg!(target_vendor = "apple") || common::is_vulkan();
    let Some(gpu) = common::gpu().filter(|_| is_asked) else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let most = d.info().max_texture;
        let normal = info(Format::Rgba8, 1);
        for info in [
            TextureInfo { width: 0, ..normal },
            TextureInfo {
                height: most + 1,
                ..normal
            },
            TextureInfo {
                levels: 9,
                ..normal
            },
            TextureInfo {
                samples: 3,
                ..normal
            },
        ] {
            let texture = d.texture(&info);
            d.write_texture(texture, 0, IRect::new(0, 0, 1, 1), &[0; 4]);
            d.begin(&pass(texture, Load::Clear(RED), CORNER));
            d.end();
            d.submit();
            d.free_texture(texture);
            assert!(d.check().is_some_and(|p| p.contains("texture")), "{info:?}");
            assert!(!d.is_lost());
        }
    })
    .unwrap();
}

/// What a shader sees must not depend on what was drawn before.
#[test]
fn numbers_are_told_again_if_a_bit_is_different() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let shown = d.texture(&info(Format::Rgba8, 1));
        let pipeline = d
            .pipeline(&PipelineInfo {
                shader: SIGN,
                layouts: &[],
                primitive: Primitive::Strip,
                mix: Mix::Replace,
                depth: Depth::Ignore,
                cull: Cull::None,
                format: Some(Format::Rgba8),
                samples: 1,
            })
            .unwrap();
        d.begin(&Pass {
            target: Some(Target::Texture(shown)),
            depth: None,
            resolve: None,
            load: Load::Clear([0.0; 4]),
            area: ALL,
        });
        let numbers = [0.0, -0.0, 0.0, -1.0, 1.0, -0.0, f32::NAN, 1.0];
        for (i, number) in numbers.into_iter().enumerate() {
            d.draw(&Draw {
                pipeline,
                uniforms: &[[SIZE as f32, SIZE as f32, number, 0.0]],
                textures: &[],
                buffers: &[],
                indices: None,
                clip: IRect::new(i as i32, 0, 1, 1),
                count: 4,
                instances: 1,
            });
        }
        d.end();
        let is = d.read(Target::Texture(shown), IRect::new(0, 0, 8, 1));
        let right = numbers.map(|n| if n.is_sign_negative() { u32::MAX } else { 0 });
        assert_eq!(is, right);
        d.free_texture(shown);
        d.free_pipeline(pipeline);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

/// A texture that was freed is nothing. Above all it isn't the window.
#[test]
fn what_is_gone_is_left_out() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    gpu.with_renderer(|r| {
        let d = r.device();
        let there = Target::Texture(d.texture(&info(Format::Rgba8, 1)));
        let gone = d.texture(&info(Format::Rgba8, 1));
        d.free_texture(gone);
        for (target, color) in [
            (there, [0.0, 1.0, 0.0, 1.0]),
            (Target::Texture(gone), [1.0; 4]),
        ] {
            d.begin(&Pass {
                target: Some(target),
                depth: None,
                resolve: None,
                load: Load::Clear(color),
                area: ALL,
            });
            d.end();
        }
        d.copy(Target::Texture(gone), ALL, there, (0, 0));
        d.copy(there, ALL, Target::Texture(gone), (0, 0));
        assert_eq!(
            d.read(Target::Texture(gone), ALL),
            [0; (SIZE * SIZE) as usize]
        );
        assert_eq!(d.read(there, ALL), [0xff00_ff00; (SIZE * SIZE) as usize]);
        assert_eq!(d.check(), None);
    })
    .unwrap();
}

/// A mesh or a shadow that is gone takes no memory, although the pipelines and pictures that used it last are still there.
#[test]
fn memory_is_given_back_at_once() {
    let Some(gpu) = common::gpu() else {
        return;
    };
    if !gpu.info().software || common::resident() == 0 {
        return common::left_out("only software has everything in the memory of the process");
    }
    // The tests beside it take memory of the same process at the same time, so it is measured in one of its own.
    if std::env::var_os("MOSAIC_TEST_ALONE").is_none() {
        // This file is a program of its own, and also a module of the tests with Vulkan.
        let name = match module_path!().split_once("::") {
            Some((_, module)) => format!("{module}::memory_is_given_back_at_once"),
            None => "memory_is_given_back_at_once".to_owned(),
        };
        let alone = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", &name, "--nocapture"])
            .env("MOSAIC_TEST_ALONE", "1")
            .output()
            .unwrap();
        let said = [alone.stdout, alone.stderr].map(|s| String::from_utf8_lossy(&s).into_owned());
        // With another name, no test would run, and that is fine for the process.
        let has_run = said[0].contains("1 passed");
        assert!(alone.status.success() && has_run, "{}", said.concat());
        return;
    }
    const PART: u32 = 1 << 20;
    const PARTS: u32 = 160;
    gpu.with_renderer(|r| {
        let d = r.device();
        let color = d.texture(&info(Format::Rgba8, 1));
        let pipelines = [0, 1].map(|_| {
            d.pipeline(&PipelineInfo {
                shader: SPACE,
                layouts: &[Layout {
                    stride: 36,
                    instances: false,
                    attributes: &[
                        (Attribute::Float(3), 0),
                        (Attribute::Float(4), 12),
                        (Attribute::Float(2), 28),
                    ],
                }],
                primitive: Primitive::Triangles,
                mix: Mix::Replace,
                depth: Depth::Ignore,
                cull: Cull::None,
                format: Some(Format::Rgba8),
                samples: 1,
            })
            .unwrap()
        });
        let part = vec![0; PART as usize];
        let [large, small] = [PARTS, 1].map(|n| {
            let buffer = d.buffer(BufferKind::Vertices, n * PART);
            for i in 0..n {
                d.write_buffer(buffer, i * PART, &part);
            }
            buffer
        });
        let draw = |d: &mut dyn Device, i: usize, buffer| {
            d.begin(&pass(color, Load::Clear(RED), ALL));
            d.draw(&Draw {
                pipeline: pipelines[i],
                uniforms: &[[1.0; 4]],
                textures: &[],
                buffers: &[(buffer, 0)],
                indices: None,
                clip: ALL,
                count: 3,
                instances: 1,
            });
            d.end();
            d.read(Target::Texture(color), CORNER);
        };
        let is_free = |before: usize| {
            let now = common::resident();
            println!("{before} kB, then {now}");
            now + 100_000 < before
        };
        draw(d, 0, large);
        draw(d, 1, small);
        let before = common::resident();
        d.free_buffer(large);
        draw(d, 1, small);
        assert!(is_free(before), "vertices");

        // 144 MB each.
        let far = d.texture(&TextureInfo::new(6000, 6000, Format::Depth));
        let picture = d.texture(&TextureInfo::new(6000, 6000, Format::Rgba8));
        let all = IRect::new(0, 0, 6000, 6000);
        d.begin(&Pass {
            depth: Some(far),
            ..pass(picture, Load::Clear(RED), all)
        });
        d.end();
        d.read(Target::Texture(picture), CORNER);
        draw(d, 1, small);
        let before = common::resident();
        d.free_texture(far);
        draw(d, 1, small);
        assert!(is_free(before), "distances");
        // The picture can still be used, with other distances and without.
        let other = d.texture(&TextureInfo::new(6000, 6000, Format::Depth));
        for depth in [None, Some(other), None] {
            d.begin(&Pass {
                depth,
                ..pass(picture, Load::Clear(GREEN), all)
            });
            d.end();
            let pixels = d.read(Target::Texture(picture), CORNER);
            assert!(pixels.iter().all(|p| *p == 0xff00_ff00));
        }
        for texture in [color, picture, other] {
            d.free_texture(texture);
        }
        d.free_buffer(small);
        for pipeline in pipelines {
            d.free_pipeline(pipeline);
        }
        assert_eq!(d.check(), None);
    })
    .unwrap();
}
