//! 256 colors for a picture, for terminals that can't have more.

use std::collections::HashMap;

/// A picture with numbers in place of its colors.
pub(super) struct Numbered {
    /// The number of each pixel's color.
    pub numbers: Vec<u8>,
    /// The colors by number, in percent of red, green and blue.
    pub colors: Vec<[u8; 3]>,
}

/// Steps of red, green and blue: 252 colors in all.
const STEPS: [i32; 3] = [6, 7, 6];

/// The same colors for every picture. The rest is made of patterns.
pub(super) fn common(pixels: &[[u8; 3]], width: usize) -> Numbered {
    let mut numbers = vec![0_u8; pixels.len()];
    // What was rounded away goes to the neighbors that come later, in this row and the next one.
    let mut errors = vec![[0_i32; 3]; (width + 2) * 2];
    for (pixels, numbers) in pixels.chunks(width).zip(numbers.chunks_mut(width)) {
        let (now, next) = errors.split_at_mut(width + 2);
        now.copy_from_slice(next);
        next.fill([0; 3]);
        for (x, (pixel, to)) in pixels.iter().zip(numbers).enumerate() {
            let mut number = 0;
            for channel in 0..3 {
                let steps = STEPS[channel] - 1;
                let wanted = (i32::from(pixel[channel]) + now[x + 1][channel] / 16).clamp(0, 255);
                let step = (wanted * steps + 127) / 255;
                let rest = wanted - step * 255 / steps;
                now[x + 2][channel] += rest * 7;
                next[x][channel] += rest * 3;
                next[x + 1][channel] += rest * 5;
                next[x + 2][channel] += rest;
                number = number * STEPS[channel] + step;
            }
            *to = number as u8;
        }
    }
    let part = |part: usize, steps: i32| (part * 100 / (steps as usize - 1)) as u8;
    let color = |n: usize| {
        let [red, green, blue] = STEPS;
        [part(n / 42, red), part(n / 6 % 7, green), part(n % 6, blue)]
    };
    Numbered {
        numbers,
        colors: (0..252).map(color).collect(),
    }
}

/// The most colors that a picture has.
const MOST: usize = 256;
/// Those that most pixels have come first, and then those that are least like any of these.
const COMMON: usize = 192;
/// With more colors than this a picture is a photo.
const PHOTO: usize = 20_000;

/// The colors that this picture has, as a program with its even areas has few. Nothing if there are so many that it needs patterns.
pub(super) fn own(pixels: &[[u8; 3]]) -> Option<Numbered> {
    // Terminals take percent, so more of them can't be told apart.
    let percent = |color: &[u8; 3]| color.map(|part| ((u32::from(part) * 100 + 127) / 255) as u8);
    let mut found: HashMap<[u8; 3], usize> = HashMap::new();
    for run in pixels.chunk_by(|a, b| a == b) {
        *found.entry(percent(&run[0])).or_default() += run.len();
        if found.len() > PHOTO {
            return None;
        }
    }
    let mut all: Vec<([u8; 3], usize)> = found.into_iter().collect();
    all.sort_unstable_by_key(|(color, count)| (usize::MAX - count, *color));
    if all.len() > MOST {
        let covered: usize = all[..COMMON].iter().map(|(_, count)| count).sum();
        if covered < pixels.len() / 10 * 7 {
            return None;
        }
    }
    let mut colors: Vec<[u8; 3]> = Vec::new();
    // For each color the nearest that is there, and how far away it is.
    let mut nearest = vec![(0_u8, u32::MAX); all.len()];
    let mut add = |color: [u8; 3], nearest: &mut Vec<(u8, u32)>| {
        let number = colors.len() as u8;
        colors.push(color);
        for (near, (other, _)) in nearest.iter_mut().zip(&all) {
            let far = distance(color, *other);
            if far < near.1 {
                *near = (number, far);
            }
        }
    };
    let common = if all.len() > MOST { COMMON } else { all.len() };
    for (color, _) in &all[..common] {
        add(*color, &mut nearest);
    }
    for _ in common..all.len().min(MOST) {
        let weight = |at: &usize| f64::from(nearest[*at].1) * (all[*at].1 as f64).sqrt();
        let farthest = (common..all.len()).max_by(|a, b| weight(a).total_cmp(&weight(b)))?;
        add(all[farthest].0, &mut nearest);
    }
    let numbers = all.iter().zip(&nearest);
    let numbers: HashMap<[u8; 3], u8> =
        numbers.map(|((color, _), near)| (*color, near.0)).collect();
    let runs = pixels.chunk_by(|a, b| a == b);
    let numbers = runs.flat_map(|run| std::iter::repeat_n(numbers[&percent(&run[0])], run.len()));
    Some(Numbered {
        numbers: numbers.collect(),
        colors,
    })
}

fn distance(a: [u8; 3], b: [u8; 3]) -> u32 {
    let part = |channel: usize, weight: u32| {
        let far = u32::from(a[channel].abs_diff(b[channel]));
        far * far * weight
    };
    // Eyes are best with green, and worst with blue.
    part(0, 3) + part(1, 6) + part(2, 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_colors_stay_as_they_are() {
        let pixels: Vec<[u8; 3]> = (0..1000).map(|n| [(n % 200) as u8, 0, 255]).collect();
        let own = own(&pixels).unwrap();
        for (pixel, number) in pixels.iter().zip(&own.numbers) {
            let color = own.colors[usize::from(*number)];
            assert_eq!(
                color,
                [((u32::from(pixel[0]) * 100 + 127) / 255) as u8, 0, 100]
            );
        }
    }

    #[test]
    fn a_small_photo_in_a_program() {
        // An even area, and a part with thousands of colors.
        let mut pixels = vec![[240, 240, 243]; 90_000];
        pixels.extend((0..5_000).map(|n| [(n % 71 * 3) as u8, (n / 71 * 3) as u8, 40]));
        let own = own(&pixels).unwrap();
        assert_eq!(own.colors.len(), 256);
        for (pixel, number) in pixels.iter().zip(&own.numbers) {
            let color = own.colors[usize::from(*number)];
            for channel in 0..3 {
                let wanted = i32::from(pixel[channel]) * 100 / 255;
                assert!(
                    (wanted - i32::from(color[channel])).abs() <= 12,
                    "{pixel:?} {color:?}"
                );
            }
        }
    }

    #[test]
    fn a_photo_gets_patterns() {
        let pixels: Vec<[u8; 3]> = (0..60_000_u32)
            .map(|n| [n as u8, (n >> 8) as u8, (n * 7) as u8])
            .collect();
        assert!(own(&pixels).is_none());
        assert!(own(&[]).unwrap().numbers.is_empty());
    }
}
