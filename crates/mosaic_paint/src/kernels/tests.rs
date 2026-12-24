//! Compares every kernel with an independent definition of its result, and every vector version with the reference.
//! Where the inputs of a channel are few enough, all of them are tried.

use super::*;
use crate::test_util::Random;

/// `round(a * b / 255)`, written so that it is evidently right.
fn mul(a: u32, b: u32) -> u32 {
    ((f64::from(a) * f64::from(b)) / 255.0).round() as u32
}

fn channels(p: u32) -> [u32; 4] {
    p.to_le_bytes().map(u32::from)
}

fn pixel(c: [u32; 4]) -> u32 {
    u32::from_le_bytes(c.map(|v| v.min(255) as u8))
}

fn over(d: u32, s: u32) -> u32 {
    let (d, s) = (channels(d), channels(s));
    pixel(std::array::from_fn(|i| s[i] + mul(d[i], 255 - s[3])))
}

fn times(p: u32, a: u32) -> u32 {
    pixel(channels(p).map(|c| mul(c, a)))
}

fn vectors() -> impl Iterator<Item = &'static Kernels> {
    Kernels::available().skip(1)
}

/// Slices with every combination of small lengths and offsets, and some long ones.
fn shapes() -> impl Iterator<Item = (usize, usize)> {
    (0..40)
        .flat_map(|n| (0..4).map(move |o| (n, o)))
        .chain([(255, 1), (256, 0), (1000, 3)])
}

#[test]
fn tables_are_distinct() {
    let names: Vec<_> = Kernels::available().map(Kernels::name).collect();
    assert_eq!(names[0], "scalar");
    assert!(names.contains(&Kernels::best().name()));
    if cfg!(target_arch = "aarch64") {
        assert_eq!(names, ["scalar", "neon"]);
    }
    if cfg!(target_arch = "x86_64") {
        assert_eq!(names[1], "sse2");
    }
    if cfg!(all(target_arch = "wasm32", target_feature = "simd128")) {
        assert_eq!(names, ["scalar", "simd128"]);
    }
}

#[test]
fn division_is_exact() {
    for v in 0..=255 * 255 {
        assert_eq!(div255(v), (f64::from(v) / 255.0).round() as u32);
    }
}

#[test]
fn scaling_all_inputs() {
    let row: Vec<u32> = (0..256).map(|v| v * 0x0101_0101).collect();
    for a in 0..=255_u8 {
        let expected: Vec<u32> = row.iter().map(|&p| times(p, a.into())).collect();
        for k in Kernels::available() {
            let mut out = row.clone();
            k.scale(&mut out, a);
            assert_eq!(out, expected, "{} {a}", k.name());
            let mut out = row.clone();
            k.scale_mask(&mut out, &[a; 256]);
            assert_eq!(out, expected, "{} {a}", k.name());
            let mut out: Vec<u8> = (0..=255).collect();
            k.mask_scale(&mut out, a);
            assert!(
                out.iter()
                    .zip(&expected)
                    .all(|(&m, &e)| u32::from(m) == e & 255)
            );
            let mut out: Vec<u8> = (0..=255).collect();
            k.mask_mul(&mut out, &[a; 256]);
            assert!(
                out.iter()
                    .zip(&expected)
                    .all(|(&m, &e)| u32::from(m) == e & 255)
            );
        }
    }
}

/// Source over destination for every value of a source channel, its alpha and a destination channel.
#[test]
fn over_all_inputs() {
    // Different values in the channels, so that a mistake that mixes them up shows.
    let dst: Vec<u32> = (0..256_u32)
        .map(|d| pixel([d, 255 - d, d ^ 0x55, d.reverse_bits() >> 24]))
        .collect();
    // The expected results come from a table of products, since 2^24 float divisions per version take too long.
    let products: Vec<u32> = (0..65536).map(|i| mul(i >> 8, i & 255)).collect();
    let expect = |d: u32, s: u32| {
        let (d, s) = (channels(d), channels(s));
        let rest = 255 - s[3];
        pixel(std::array::from_fn(|i| {
            s[i] + products[(d[i] << 8 | rest) as usize]
        }))
    };
    let (mut expected, mut out) = (vec![0; 256], vec![0; 256]);
    for a in 0..256_u32 {
        for c in 0..256_u32 {
            // Includes sources that aren't valid premultiplied colors: they must saturate everywhere alike.
            let src = pixel([c, c ^ 0x0f, 255 - c, a]);
            for (e, &d) in expected.iter_mut().zip(&dst) {
                *e = expect(d, src);
            }
            for k in Kernels::available() {
                out.copy_from_slice(&dst);
                k.over_solid(&mut out, src);
                assert_eq!(out, expected, "{} {src:08x}", k.name());
                out.copy_from_slice(&dst);
                k.over(&mut out, &[src; 256]);
                assert_eq!(out, expected, "{} {src:08x}", k.name());
            }
        }
    }
}

/// One color through a mask, for every value of alpha, mask and destination.
#[test]
fn mask_all_inputs() {
    let dst: Vec<u32> = (0..256_u32)
        .map(|d| pixel([d, 255 - d, d ^ 0x55, d]))
        .collect();
    let (mut expected, mut out) = (vec![0; 256], vec![0; 256]);
    for a in 0..256_u32 {
        let color = pixel([a, a / 2, a / 3, a]);
        for m in 0..=255_u8 {
            let src = times(color, m.into());
            for (e, &d) in expected.iter_mut().zip(&dst) {
                *e = over_px(d, src);
            }
            for k in Kernels::available() {
                out.copy_from_slice(&dst);
                k.over_solid_mask(&mut out, &[m; 256], color);
                assert_eq!(out, expected, "{} {color:08x} {m}", k.name());
                out.copy_from_slice(&dst);
                k.over_mask(&mut out, &[color; 256], &[m; 256]);
                assert_eq!(out, expected, "{} {color:08x} {m}", k.name());
            }
        }
    }
}

/// The formulas of CSS blending in real numbers.
fn ideal_blend(mode: Blend, d: f64, s: f64, da: f64, sa: f64) -> f64 {
    let both = |b: f64| s * (1.0 - da) + d * (1.0 - sa) + b;
    match mode {
        Blend::Normal => s + d * (1.0 - sa),
        Blend::Multiply => both(s * d),
        Blend::Screen => s + d - s * d,
        Blend::Overlay if 2.0 * d <= da => both(2.0 * s * d),
        Blend::Overlay => both(sa * da - 2.0 * (da - d) * (sa - s)),
        Blend::Darken => both((s * da).min(d * sa)),
        Blend::Lighten => both((s * da).max(d * sa)),
        Blend::Plus => (s + d).min(1.0),
        Blend::Difference => s + d - 2.0 * (s * da).min(d * sa),
    }
}

#[test]
fn blending() {
    let mut random = Random::new(3);
    let mut alphas = vec![
        (255, 255),
        (0, 255),
        (255, 0),
        (0, 0),
        (128, 255),
        (255, 128),
    ];
    alphas.extend((0..10).map(|_| (random.below(256), random.below(256))));
    for mode in Blend::ALL {
        for &(da, sa) in &alphas {
            let mut dst = Vec::new();
            let mut src = Vec::new();
            for d in 0..=da {
                for s in 0..=sa {
                    dst.push(pixel([d, da - d, d / 2, da]));
                    src.push(pixel([s, s, sa - s, sa]));
                }
            }
            let mut expected = dst.clone();
            SCALAR.blend(mode, &mut expected, &src);
            for ((&d, &s), &e) in dst.iter().zip(&src).zip(&expected) {
                let (d, s, e) = (channels(d), channels(s), channels(e));
                let unit = |v: u32| f64::from(v) / 255.0;
                for i in 0..3 {
                    let ideal = ideal_blend(mode, unit(d[i]), unit(s[i]), unit(da), unit(sa));
                    let off = (ideal * 255.0 - f64::from(e[i])).abs();
                    assert!(off <= 2.0, "{mode:?} {d:?} {s:?} {e:?} {ideal}");
                    assert!(e[i] <= e[3], "{mode:?} {d:?} {s:?} {e:?}");
                }
            }
            for k in vectors() {
                let mut out = dst.clone();
                k.blend(mode, &mut out, &src);
                assert_eq!(out, expected, "{} {mode:?} {da} {sa}", k.name());
            }
        }
        // Anything goes in, the same comes out.
        for (n, _) in shapes() {
            let dst: Vec<u32> = (0..n).map(|_| random.next()).collect();
            let src: Vec<u32> = (0..n).map(|_| random.next()).collect();
            let mut expected = dst.clone();
            SCALAR.blend(mode, &mut expected, &src);
            for k in vectors() {
                let mut out = dst.clone();
                k.blend(mode, &mut out, &src);
                assert_eq!(out, expected, "{} {mode:?}", k.name());
            }
        }
    }
}

/// Runs a kernel on the same random data with every version, for many lengths and offsets.
fn same_pixels(seed: u32, run: impl Fn(&Kernels, &mut [u32], &[u32], &[u8], &mut Random)) {
    let mut random = Random::new(seed);
    for (n, offset) in shapes() {
        for _ in 0..4 {
            let dst: Vec<u32> = (0..n + 8).map(|_| random.premultiplied()).collect();
            let src: Vec<u32> = (0..n + 8).map(|_| random.premultiplied()).collect();
            let mask: Vec<u8> = random.mask(n + 8);
            let arguments = random.clone();
            let run = |k: &Kernels| {
                let mut out = dst.clone();
                let range = offset..offset + n;
                run(
                    k,
                    &mut out[range.clone()],
                    &src[range.clone()],
                    &mask[range],
                    &mut arguments.clone(),
                );
                out
            };
            let expected = run(&SCALAR);
            for k in vectors() {
                assert_eq!(run(k), expected, "{} {n} {offset}", k.name());
            }
            random.next();
        }
    }
}

#[test]
fn pixels_match_the_reference() {
    same_pixels(1, |k, dst, src, _, _| k.over(dst, src));
    same_pixels(2, |k, dst, src, mask, _| k.over_mask(dst, src, mask));
    same_pixels(3, |k, dst, _, mask, r| {
        k.over_solid_mask(dst, mask, r.premultiplied());
    });
    same_pixels(4, |k, dst, _, mask, r| {
        k.over_solid_mask(dst, mask, r.next() | 0xff00_0000);
    });
    same_pixels(5, |k, dst, _, _, r| k.over_solid(dst, r.premultiplied()));
    same_pixels(6, |k, dst, _, _, r| k.scale(dst, r.next() as u8));
    same_pixels(7, |k, dst, _, mask, _| k.scale_mask(dst, mask));
    same_pixels(8, |k, dst, _, _, r| k.fill(dst, r.next()));
    same_pixels(9, |k, dst, src, _, _| k.swap_rb(dst, src));
    same_pixels(10, |k, dst, src, _, _| {
        let (n, half) = (dst.len() / 2, src.len() / 2);
        k.halve(&mut dst[..n / 2], &src[..half], &src[half..]);
    });
}

#[test]
fn swapping_moves_red_and_blue() {
    let mut out = [0; 9];
    for k in Kernels::available() {
        k.swap_rb(&mut out, &[0x1122_3344; 9]);
        assert_eq!(out, [0x1144_3322; 9]);
    }
}

#[test]
fn halving_averages() {
    let mut random = Random::new(12);
    for _ in 0..1000 {
        let p: [u32; 4] = std::array::from_fn(|_| random.next());
        let expected = std::array::from_fn(|c| {
            let sum: u32 = p.iter().map(|&p| channels(p)[c]).sum();
            (sum + 2) / 4
        });
        assert_eq!(average4(p[0], p[1], p[2], p[3]), pixel(expected));
    }
}

#[test]
fn masks_match_the_reference() {
    let mut random = Random::new(20);
    for (n, _) in shapes() {
        let (a, b) = (random.mask(n * 5), random.mask(n * 5));
        let factor = random.next() as u8;
        let (mut product, mut scaled) = (a.clone(), a.clone());
        SCALAR.mask_mul(&mut product, &b);
        SCALAR.mask_scale(&mut scaled, factor);
        for k in vectors() {
            let (mut p, mut s) = (a.clone(), a.clone());
            k.mask_mul(&mut p, &b);
            k.mask_scale(&mut s, factor);
            assert_eq!((p, s), (product.clone(), scaled.clone()), "{}", k.name());
        }
    }
}

#[test]
fn glyphs_touch_only_their_rows() {
    let mut random = Random::new(30);
    for _ in 0..300 {
        let (width, rows) = (
            8 * (1 + random.below(4) as usize),
            1 + random.below(9) as usize,
        );
        let stride = width + random.below(20) as usize;
        let before: Vec<u32> = (0..stride * rows + 3)
            .map(|_| random.premultiplied())
            .collect();
        let mask = random.mask(width * rows);
        let color = random.premultiplied();
        let mut expected = before.clone();
        for y in 0..rows {
            for x in 0..width {
                let d = &mut expected[y * stride + x];
                *d = over(*d, times(color, mask[y * width + x].into()));
            }
        }
        for k in Kernels::available() {
            let mut out = before.clone();
            k.glyph(&mut out, stride, &mask, width, color);
            assert_eq!(out, expected, "{} {width}x{rows} {stride}", k.name());
        }
    }
}

fn floats(k: &Kernels, n: usize, run: impl Fn(&Kernels, &mut [f32])) -> Vec<u32> {
    let mut out = vec![0.0; n];
    run(k, &mut out);
    out.iter().map(|v| v.to_bits()).collect()
}

type Positions<'a> = &'a dyn Fn(&Kernels, &mut [f32]);

#[test]
fn positions_match_the_reference() {
    let mut random = Random::new(40);
    for (n, _) in shapes() {
        for _ in 0..4 {
            let x0 = random.below(20_000) as i32 - 10_000;
            let scale = [0.001, 0.1, 1.0, 50.0][random.below(4) as usize];
            let m: [f32; 4] = std::array::from_fn(|_| random.range(-1.0, 1.0) * scale);
            let runs: [Positions; 4] = [
                &|k, out| k.linear(out, x0, m[0], m[1]),
                &|k, out| k.radial(out, x0, &m),
                &|k, out| k.conic(out, x0, &m),
                &|k, out| {
                    SCALAR.conic(out, x0, &m);
                    k.turn(out, m[0].clamp(-1.0, 1.0));
                },
            ];
            for (i, run) in runs.iter().enumerate() {
                let expected = floats(&SCALAR, n, run);
                for k in vectors() {
                    assert_eq!(floats(k, n, run), expected, "{} {i} {n}", k.name());
                }
            }
        }
    }
}

#[test]
fn conic_is_the_angle() {
    let mut out = [0.0_f32; 64];
    for y in -40..40 {
        for k in Kernels::available() {
            // Row y of a grid of points around the origin.
            k.conic(&mut out, -32, &[1.0, -0.25, 0.0, y as f32]);
            for (i, &t) in out.iter().enumerate() {
                let x = i as f64 - 32.0 + 0.25;
                let expected = (f64::from(y).atan2(x) / std::f64::consts::TAU).rem_euclid(1.0);
                let off = (f64::from(t) - expected).abs();
                assert!(
                    off.min(1.0 - off) < 1e-6,
                    "{x} {y}: {t} instead of {expected}"
                );
            }
        }
    }
    // The center itself has no angle, but must have a value.
    for k in Kernels::available() {
        k.conic(&mut out, 0, &[0.0; 4]);
        assert_eq!(out, [0.0; 64]);
    }
}

fn random_ramp(random: &mut Random) -> Ramp {
    let mut segments = Vec::new();
    let mut start = random.range(-0.5, 0.5);
    for _ in 0..1 + random.below(5) {
        let alpha = random.range(0.0, 255.0);
        let base = [0, 1, 2, 3].map(|c| {
            if c == 3 {
                alpha
            } else {
                random.range(0.0, alpha)
            }
        });
        segments.push(Segment {
            start,
            origin: start,
            base,
            slope: [0; 4].map(|_| random.range(-300.0, 300.0)),
        });
        start += random.range(0.0, 0.5);
    }
    Ramp { segments }
}

#[test]
fn ramps_match_the_reference() {
    let mut random = Random::new(50);
    for (n, _) in shapes() {
        for _ in 0..8 {
            let ramp = random_ramp(&mut random);
            let (step, start) = (random.range(-0.02, 0.02), random.range(-0.5, 1.5));
            let mut t = vec![0.0; n];
            SCALAR.linear(&mut t, 0, step, start);
            if n > 3 {
                (t[1], t[2]) = (f32::INFINITY, f32::NEG_INFINITY);
            }
            let mut expected = vec![0; n];
            SCALAR.ramp(&mut expected, &t, &ramp);
            for k in vectors() {
                let mut out = vec![0; n];
                k.ramp(&mut out, &t, &ramp);
                assert_eq!(out, expected, "{} {n}", k.name());
            }
        }
    }
}

#[test]
fn sampling_matches_the_reference() {
    let mut random = Random::new(60);
    for (n, _) in shapes() {
        for _ in 0..4 {
            let (width, height) = (1 + random.below(30) as usize, 1 + random.below(30) as usize);
            let pixels: Vec<u32> = (0..width * height)
                .map(|_| random.premultiplied())
                .collect();
            let tex = Texture::new(&pixels, width, height).unwrap();
            let mut position = |size: usize| {
                (f64::from(random.range(-2.0, size as f32 + 2.0)) * 4_294_967_296.0) as i64
            };
            let at = [position(width), position(height)];
            let step = [position(2) - (1 << 32), position(1) / 8];
            let mut expected = vec![0; n];
            SCALAR.bilinear(&mut expected, &tex, at, step);
            for k in vectors() {
                let mut out = vec![0; n];
                k.bilinear(&mut out, &tex, at, step);
                assert_eq!(out, expected, "{} {n}", k.name());
            }
        }
    }
}

#[test]
fn sampling_is_bilinear() {
    let pixels: Vec<u32> = (0..12)
        .map(|i| pixel([i * 20, 255 - i * 20, i * i, 255]))
        .collect();
    let tex = Texture::new(&pixels, 4, 3).unwrap();
    let mut random = Random::new(61);
    for _ in 0..2000 {
        // Whole multiples of 1/256, the precision of the fractions.
        let at = [
            random.below(5 * 256) as i64 - 256,
            random.below(4 * 256) as i64 - 256,
        ];
        let mut out = [0];
        SCALAR.bilinear(&mut out, &tex, at.map(|v| v << 24), [0, 0]);
        let unit = at.map(|v| v as f64 / 256.0);
        let get = |x: i64, y: i64| channels(pixels[(y.clamp(0, 2) * 4 + x.clamp(0, 3)) as usize]);
        let (x, y) = (unit[0].floor(), unit[1].floor());
        let (fx, fy) = (unit[0] - x, unit[1] - y);
        for c in 0..4 {
            let at = |dx: i64, dy: i64| f64::from(get(x as i64 + dx, y as i64 + dy)[c]);
            let top = at(0, 0) * (1.0 - fx) + at(1, 0) * fx;
            let bottom = at(0, 1) * (1.0 - fx) + at(1, 1) * fx;
            let ideal = top * (1.0 - fy) + bottom * fy;
            assert!((ideal - f64::from(channels(out[0])[c])).abs() <= 0.51);
        }
    }
}

/// Lines with their pixels interleaved the way a kernel wants them, and the result put back into order.
fn blurred(
    k: &Kernels,
    lines: &[Vec<u32>],
    n: usize,
    run: impl Fn(&Kernels, &[u32], &mut [u32], usize),
) -> Vec<Vec<u32>> {
    lines
        .chunks_exact(k.lines())
        .flat_map(|group| {
            let interleaved: Vec<u32> = (0..group[0].len())
                .flat_map(|i| group.iter().map(move |l| l[i]))
                .collect();
            let stride = k.lines() + 3;
            let mut out = vec![0; n * stride];
            run(k, &interleaved, &mut out, stride);
            (0..k.lines())
                .map(|l| (0..n).map(|i| out[i * stride + l]).collect())
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn blurs_match_the_definition() {
    let mut random = Random::new(70);
    for (n, _) in shapes().filter(|s| s.0 > 0) {
        for sigma in [2.5, 3.0, 7.7, 11.1, 16.0] {
            let plan = BoxPlan::new(sigma);
            let reach = plan.reach();
            let lines: Vec<Vec<u32>> = (0..2)
                .map(|_| (0..n + 2 * reach).map(|_| random.premultiplied()).collect())
                .collect();
            let weights = combined(&plan);
            let total: u64 = weights.iter().sum();
            let expected: Vec<Vec<u32>> = lines
                .iter()
                .map(|line| {
                    line.windows(weights.len())
                        .map(|w| {
                            pixel(std::array::from_fn(|c| {
                                let sum: u64 = w
                                    .iter()
                                    .zip(&weights)
                                    .map(|(&p, w)| u64::from(channels(p)[c]) * w)
                                    .sum();
                                ((sum * 2 + total) / (total * 2)) as u32
                            }))
                        })
                        .collect()
                })
                .collect();
            let reference = blurred(&SCALAR, &lines, n, |k, line, dst, stride| {
                k.blur_lines(line, dst, stride, n, &plan);
            });
            for (a, b) in reference.iter().flatten().zip(expected.iter().flatten()) {
                let (a, b) = (channels(*a), channels(*b));
                // The scale is rounded, so exact halves may go the other way.
                assert!((0..4).all(|c| a[c].abs_diff(b[c]) <= 1 && a[c] <= a[3]));
            }
            for k in vectors() {
                let out = blurred(k, &lines, n, |k, line, dst, stride| {
                    k.blur_lines(line, dst, stride, n, &plan);
                });
                assert_eq!(out, reference, "{} {n} {sigma}", k.name());
            }
        }
        let weights: Vec<f32> = (0..1 + 2 * random.below(5))
            .map(|_| random.range(0.0, 0.3))
            .collect();
        let lines: Vec<Vec<u32>> = (0..2)
            .map(|_| {
                (0..n + weights.len())
                    .map(|_| random.premultiplied())
                    .collect()
            })
            .collect();
        let run = |k: &Kernels| {
            blurred(k, &lines, n, |k, line, dst, stride| {
                k.weigh_lines(line, dst, stride, n, &weights);
            })
        };
        let reference = run(&SCALAR);
        for k in vectors() {
            assert_eq!(run(k), reference, "{} {n}", k.name());
        }
    }
}

/// The weights of three box filters after one another, as one filter.
fn combined(plan: &BoxPlan) -> Vec<u64> {
    let mut weights = vec![1];
    for size in plan.sizes {
        let mut next = vec![0; weights.len() + size - 1];
        for (i, w) in weights.iter().enumerate() {
            next[i..i + size].iter_mut().for_each(|v| *v += w);
        }
        weights = next;
    }
    weights
}

#[test]
fn boxes_come_close_to_a_gaussian() {
    for i in 0..=135 {
        let sigma = 2.5 + 0.1 * f64::from(i);
        let plan = BoxPlan::new(sigma as f32);
        let weights = combined(&plan);
        assert_eq!(weights.len(), 2 * plan.reach() + 1);
        let total: u64 = weights.iter().sum();
        // Compared as blurred edges, which is what people see: the difference is a few levels at most.
        let (mut edge, mut ideal) = (0.0, 0.0);
        for (x, &w) in (-(plan.reach() as i32)..).zip(&weights) {
            edge += w as f64 / total as f64;
            for step in 0..16 {
                let x = (f64::from(x) - 0.5 + (f64::from(step) + 0.5) / 16.0) / sigma;
                ideal += (-x * x / 2.0).exp() / (sigma * std::f64::consts::TAU.sqrt()) / 16.0;
            }
            assert!((edge - ideal).abs() < 0.026, "{sigma} {x}: {edge} {ideal}");
        }
    }
}

#[test]
fn float_masks_match_the_reference() {
    let mut random = Random::new(80);
    for (n, _) in shapes() {
        let a: Vec<f32> = (0..n).map(|_| random.range(-0.1, 1.1)).collect();
        let b: Vec<f32> = (0..n).map(|_| random.range(0.0, 1.0)).collect();
        let w = random.range(-1.0, 1.0);
        let run = |k: &Kernels| {
            let mut sum = a.clone();
            k.add_scaled(&mut sum, &b, w);
            let mut bytes = vec![0; n];
            k.to_bytes(&mut bytes, &a);
            (sum.iter().map(|v| v.to_bits()).collect::<Vec<_>>(), bytes)
        };
        let expected = run(&SCALAR);
        for (&b, &v) in expected.1.iter().zip(&a) {
            assert_eq!(f64::from(b), (f64::from(v.clamp(0.0, 1.0)) * 255.0).round());
        }
        for k in vectors() {
            assert_eq!(run(k), expected, "{} {n}", k.name());
        }
    }
}
