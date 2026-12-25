//! Unpacks lists in the format of meshoptimizer, which the extensions `EXT_meshopt_compression` and
//! `KHR_meshopt_compression` of glTF describe.
//!
//! Neighbors in a mesh are alike, so what is kept is how each vertex differs from the one before, byte by byte, and how
//! each triangle continues those before it. A result has the size that was asked for, whatever is in the packed bytes.

/// What a list has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Mode {
    /// Items of `stride` bytes, such as vertices.
    Attributes,
    /// Three indices for each triangle.
    Triangles,
    /// Indices in any order.
    Indices,
}

/// How numbers were changed before they were packed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Filter {
    None,
    /// Directions, as places on an octahedron that is folded flat.
    Octahedral,
    /// Turns, without the largest of their four numbers.
    Quaternion,
    /// Numbers with a point, as whole ones and the power of 2 to multiply them by.
    Exponential,
    /// Colors, as brightness and two differences.
    Color,
}

/// The most bytes that an item can have.
const LONGEST: usize = 256;

/// Unpacks `count` items of `stride` bytes. Nothing if the bytes aren't what they should be.
pub(super) fn unpack(
    bytes: &[u8],
    count: usize,
    stride: usize,
    mode: Mode,
    filter: Filter,
) -> Option<Vec<u8>> {
    if mode != Mode::Attributes {
        let indices = if mode == Mode::Triangles {
            triangles(bytes, count)
        } else {
            indices(bytes, count)
        }?;
        return match stride {
            2 => Some(
                indices
                    .iter()
                    .flat_map(|&i| (i as u16).to_le_bytes())
                    .collect(),
            ),
            4 => Some(indices.iter().flat_map(|i| i.to_le_bytes()).collect()),
            _ => None,
        };
    }
    let fits = match filter {
        Filter::None | Filter::Exponential => true,
        Filter::Octahedral | Filter::Color => matches!(stride, 4 | 8),
        Filter::Quaternion => stride == 8,
    };
    if !fits || stride == 0 || stride > LONGEST || !stride.is_multiple_of(4) {
        return None;
    }
    let mut out = attributes(bytes, count, stride)?;
    match (filter, stride) {
        (Filter::None, _) => {}
        (Filter::Exponential, _) => each(&mut out, exponential),
        (Filter::Octahedral, 4) => each(&mut out, |v| shorts(v, 127.0, octahedral)),
        (Filter::Octahedral, _) => each(&mut out, |v| wide(v, 32767.0, octahedral)),
        (Filter::Quaternion, _) => each(&mut out, quaternion),
        (Filter::Color, 4) => each(&mut out, |v: [u8; 4]| {
            let [y, a, b, alpha] = v;
            let parts = [y.into(), (a as i8).into(), (b as i8).into(), alpha.into()];
            color(parts, 255.0).map(|v| v as u8)
        }),
        (Filter::Color, _) => each(&mut out, |v: [u8; 8]| {
            let [y, a, b, alpha] = halves(v);
            let parts = [y.into(), (a as i16).into(), (b as i16).into(), alpha.into()];
            whole(color(parts, 65535.0).map(|v| v as u16))
        }),
    }
    Some(out)
}

/// Bytes that are read from the front.
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(first)
    }

    /// A number with seven bits in each byte, the lowest first.
    fn number(&mut self) -> Option<u32> {
        let mut number = 0;
        for i in 0..5 {
            let byte = self.byte()?;
            number |= u32::from(byte & 0x7f) << (7 * i);
            if byte < 0x80 {
                return Some(number);
            }
        }
        None
    }

    /// Sixteen bytes that take `bits` each. Those that don't fit have all their bits set, and follow.
    fn sixteen(&mut self, bits: usize, out: &mut [u8; 16]) -> Option<()> {
        match bits {
            0 => *out = [0; 16],
            8 => out.copy_from_slice(self.take(16)?),
            _ => {
                let small = self.take(bits * 2)?;
                let most = (1_u8 << bits) - 1;
                let each = 8 / bits;
                for (i, out) in out.iter_mut().enumerate() {
                    // The highest bits come first, but not if there is only one for each.
                    let place = if bits == 1 {
                        i % 8
                    } else {
                        8 - bits * (i % each + 1)
                    };
                    let value = small[i / each] >> place & most;
                    *out = if value == most { self.byte()? } else { value };
                }
            }
        }
        Some(())
    }
}

/// A whole number whose lowest bit says that it is negative.
const fn signed(v: u32) -> u32 {
    v >> 1 ^ (v & 1).wrapping_neg()
}

/// Four bytes that are added each by itself.
const fn add_bytes(a: u32, b: u32) -> u32 {
    const LOW: u32 = 0x7f7f_7f7f;
    (a & LOW).wrapping_add(b & LOW) ^ (a ^ b) & !LOW
}

/// Two numbers of 16 bits that are added each by itself.
const fn add_halves(a: u32, b: u32) -> u32 {
    const LOW: u32 = 0x7fff_7fff;
    (a & LOW).wrapping_add(b & LOW) ^ (a ^ b) & !LOW
}

/// Items in blocks. In each, the first bytes of all items come first, then all second ones.
fn attributes(bytes: &[u8], count: usize, stride: usize) -> Option<Vec<u8>> {
    let has_modes = match bytes.first()? {
        0xa0 => false,
        0xa1 => true,
        _ => return None,
    };
    // At the end is what the first item differs from, and with modes, how each four bytes differ.
    let (length, least) = if has_modes {
        (stride + stride / 4, 24)
    } else {
        (stride, 32)
    };
    let end = bytes.len().checked_sub(length.max(least))?;
    let mut input = Input(bytes.get(1..end)?);
    let (first, kinds) = bytes[bytes.len() - length..].split_at(stride);
    let mut last = [0; LONGEST];
    last[..stride].copy_from_slice(first);

    let mut out = vec![0; count.checked_mul(stride)?];
    let in_block = ((0x2000 / stride) & !15).min(256);
    for block in out.chunks_mut(in_block * stride) {
        let count = block.len() / stride;
        let modes = input.take(kinds.len())?;
        for (four, last) in last[..stride].as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let mut columns = [[0_u8; 256]; 4];
            for (i, column) in columns.iter_mut().enumerate() {
                let sizes = match modes.get(four).map(|mode| mode >> (i * 2) & 3) {
                    None => [0, 2, 4, 8],
                    Some(0) => [0, 1, 2, 4],
                    Some(1) => [1, 2, 4, 8],
                    // Nothing differs.
                    Some(2) => continue,
                    Some(_) => {
                        column[..count].copy_from_slice(input.take(count)?);
                        continue;
                    }
                };
                let groups = count.div_ceil(16);
                let which = input.take(groups.div_ceil(4))?;
                let (parts, _) = column.as_chunks_mut::<16>();
                for (group, part) in parts[..groups].iter_mut().enumerate() {
                    let size = which[group / 4] >> (group % 4 * 2) & 3;
                    input.sixteen(sizes[usize::from(size)], part)?;
                }
            }
            let mut value = u32::from_le_bytes([last[0], last[1], last[2], last[3]]);
            let kind = kinds.get(four).copied().unwrap_or(0);
            let next: fn(u32, u32, u32) -> u32 = match kind & 3 {
                0 => |value, by, _| {
                    let by = (by >> 1 & 0x7f7f_7f7f) ^ ((by & 0x0101_0101) * 0xff);
                    add_bytes(value, by)
                },
                1 => |value, by, _| {
                    let by = (by >> 1 & 0x7fff_7fff) ^ ((by & 0x0001_0001) * 0xffff);
                    add_halves(value, by)
                },
                2 => |value, by, turn| value ^ by.rotate_right(turn),
                _ => return None,
            };
            let [a, b, c, d] = &columns;
            let by = a.iter().zip(b).zip(c).zip(d);
            for (item, (((a, b), c), d)) in block.chunks_exact_mut(stride).zip(by) {
                value = next(
                    value,
                    u32::from_le_bytes([*a, *b, *c, *d]),
                    (kind >> 4).into(),
                );
                item[four * 4..][..4].copy_from_slice(&value.to_le_bytes());
            }
            last.copy_from_slice(&value.to_le_bytes());
        }
    }
    input.0.is_empty().then_some(out)
}

/// The last ones of something, by how long ago they came.
struct Recent<T, const N: usize> {
    list: [T; N],
    next: usize,
}

impl<T: Copy, const N: usize> Recent<T, N> {
    fn push(&mut self, value: T) {
        self.list[self.next % N] = value;
        self.next = (self.next + 1) % N;
    }

    /// 0 is the last one.
    fn get(&self, ago: u8) -> T {
        self.list[(self.next + N - 1 - usize::from(ago) % N) % N]
    }
}

/// Triangles, each as an edge of one before it and a corner.
fn triangles(bytes: &[u8], count: usize) -> Option<Vec<u32>> {
    if *bytes.first()? != 0xe1 || !count.is_multiple_of(3) {
        return None;
    }
    // One byte for each triangle, then numbers of any length, and at the end the 16 most frequent ways to begin anew.
    let mut data = Input(bytes);
    data.byte()?;
    let codes = data.take(count / 3)?;
    let (rest, frequent) = data.0.split_last_chunk::<16>()?;
    data.0 = rest;

    let mut edges = Recent {
        list: [(0, 0); 16],
        next: 0,
    };
    let mut corners = Recent {
        list: [0; 16],
        next: 0,
    };
    // The next one that wasn't there yet, and the last one that was written as a number.
    let (mut new, mut last) = (0_u32, 0_u32);
    let fresh = |new: &mut u32| {
        *new = new.wrapping_add(1);
        new.wrapping_sub(1)
    };
    let mut out = Vec::with_capacity(count);
    for code in codes {
        let (edge, corner) = (code >> 4, code & 15);
        if edge < 15 {
            let (a, b) = edges.get(edge);
            let c = match corner {
                0 => fresh(&mut new),
                1..=12 => corners.get(corner),
                _ => {
                    last = match corner {
                        13 => last.wrapping_sub(1),
                        14 => last.wrapping_add(1),
                        _ => last.wrapping_add(signed(data.number()?)),
                    };
                    last
                }
            };
            if !(1..=12).contains(&corner) {
                corners.push(c);
            }
            edges.push((c, b));
            edges.push((a, c));
            out.extend([a, b, c]);
            continue;
        }
        let two = match frequent.get(usize::from(corner)) {
            Some(two) if corner < 14 => *two,
            _ => data.byte()?,
        };
        if corner >= 14 && two == 0 {
            new = 0;
        }
        let mut number = |data: &mut Input| {
            last = last.wrapping_add(signed(data.number()?));
            Some(last)
        };
        let a = if corner == 15 {
            number(&mut data)?
        } else {
            fresh(&mut new)
        };
        // Those that were there already are counted from before this triangle.
        let mut other = |code: u8| {
            Some(match code {
                0 => (fresh(&mut new), true),
                15 if corner >= 14 => (number(&mut data)?, true),
                _ => (corners.get(code - 1), false),
            })
        };
        let (b, is_new_b) = other(two >> 4)?;
        let (c, is_new_c) = other(two & 15)?;
        corners.push(a);
        if is_new_b {
            corners.push(b);
        }
        if is_new_c {
            corners.push(c);
        }
        edges.push((b, a));
        edges.push((c, b));
        edges.push((a, c));
        out.extend([a, b, c]);
    }
    data.0.is_empty().then_some(out)
}

/// Indices, each as the difference from one of two before it.
fn indices(bytes: &[u8], count: usize) -> Option<Vec<u32>> {
    if *bytes.first()? != 0xd1 {
        return None;
    }
    let mut data = Input(bytes.get(1..bytes.len().checked_sub(4)?)?);
    // Every index has a byte at least.
    if data.0.len() < count {
        return None;
    }
    let mut last = [0_u32; 2];
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let number = data.number()?;
        let last = &mut last[(number & 1) as usize];
        *last = last.wrapping_add(signed(number >> 1));
        out.push(*last);
    }
    data.0.is_empty().then_some(out)
}

/// Changes every item.
fn each<const N: usize>(bytes: &mut [u8], change: impl Fn([u8; N]) -> [u8; N]) {
    for item in bytes.as_chunks_mut::<N>().0 {
        *item = change(*item);
    }
}

fn halves(v: [u8; 8]) -> [u16; 4] {
    std::array::from_fn(|i| u16::from_le_bytes([v[i * 2], v[i * 2 + 1]]))
}

fn whole(v: [u16; 4]) -> [u8; 8] {
    std::array::from_fn(|i| v[i / 2].to_le_bytes()[i % 2])
}

/// Changes four small numbers.
fn shorts(v: [u8; 4], most: f32, change: fn([f32; 4], f32) -> [f32; 4]) -> [u8; 4] {
    change(v.map(|v| f32::from(v as i8)), most).map(|v| v as i8 as u8)
}

/// Changes four larger numbers.
fn wide(v: [u8; 8], most: f32, change: fn([f32; 4], f32) -> [f32; 4]) -> [u8; 8] {
    whole(change(halves(v).map(|v| f32::from(v as i16)), most).map(|v| v as i16 as u16))
}

/// A direction from its place on the octahedron. The third number is what stands for 1, and the last one isn't a part of it.
fn octahedral([x, y, one, other]: [f32; 4], most: f32) -> [f32; 4] {
    let (x, y) = (x / one, y / one);
    let z = 1.0 - x.abs() - y.abs();
    // The lower half is folded outwards.
    let fold = (-z).max(0.0);
    let (x, y) = (x - fold.copysign(x), y - fold.copysign(y));
    let scale = most / (x * x + y * y + z * z).sqrt();
    let [x, y, z] = [x, y, z].map(|v| (v * scale).round());
    [x, y, z, other]
}

/// A turn from three of its numbers. The lowest two bits of the last one say which is missing, and all of it what stands for 1.
fn quaternion(v: [u8; 8]) -> [u8; 8] {
    let [x, y, z, w] = halves(v);
    let scale = std::f32::consts::FRAC_1_SQRT_2 / f32::from((w | 3) as i16);
    let [x, y, z] = [x, y, z].map(|v| f32::from(v as i16) * scale);
    let missing = (1.0 - x * x - y * y - z * z).max(0.0).sqrt();
    let mut out = [0; 4];
    for (i, v) in [missing, x, y, z].into_iter().enumerate() {
        out[(usize::from(w) + i) % 4] = (v * 32767.0).round() as i16 as u16;
    }
    whole(out)
}

fn exponential(v: [u8; 4]) -> [u8; 4] {
    let v = i32::from_le_bytes(v);
    let power = f32::from_bits((((v >> 24) + 127) as u32) << 23);
    (power * (v << 8 >> 8) as f32).to_le_bytes()
}

/// A color. The highest bit of the last number says how many bits the others have.
fn color([y, orange, green, alpha]: [i32; 4], most: f32) -> [f32; 4] {
    let bits = 32 - alpha.leading_zeros();
    let whole = (1_i32 << bits) - 1;
    // The last bit is lost to the highest one.
    let alpha = alpha & whole >> 1;
    let alpha = alpha << 1 | alpha & 1;
    let scale = most / whole as f32;
    let [red, blue] = [y + orange - green, y - orange - green];
    [red, y + green, blue, alpha].map(|v| (v as f32 * scale).round())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODES: [Mode; 3] = [Mode::Attributes, Mode::Triangles, Mode::Indices];
    const FILTERS: [Filter; 5] = [
        Filter::None,
        Filter::Octahedral,
        Filter::Quaternion,
        Filter::Exponential,
        Filter::Color,
    ];

    /// A list, and what meshoptimizer unpacks from it.
    struct Case<'a> {
        mode: Mode,
        filter: Filter,
        stride: usize,
        count: usize,
        packed: &'a [u8],
        expected: &'a [u8],
    }

    impl Case<'_> {
        fn unpack(&self, packed: &[u8]) -> Option<Vec<u8>> {
            unpack(packed, self.count, self.stride, self.mode, self.filter)
        }
    }

    /// The lists that `tools/packed.mjs` has made.
    fn cases(file: &[u8]) -> Vec<Case<'_>> {
        let mut input = Input(file);
        let mut cases = Vec::new();
        while let Some(head) = input.take(12) {
            let word = |at: usize| u32::from_le_bytes(*head[at..].first_chunk().unwrap()) as usize;
            let stride = usize::from(u16::from_le_bytes([head[2], head[3]]));
            let packed = input.take(word(8)).unwrap();
            cases.push(Case {
                mode: MODES[usize::from(head[0])],
                filter: FILTERS[usize::from(head[1])],
                stride,
                count: word(4),
                packed,
                expected: input.take(word(4) * stride).unwrap(),
            });
        }
        cases
    }

    /// How far two results are from each other, in steps of their numbers.
    fn distance(case: &Case, own: &[u8]) -> i32 {
        let steps = |bytes: &[u8]| -> Vec<i32> {
            let signed = case.filter != Filter::Color;
            match (case.filter, case.stride) {
                (Filter::None | Filter::Exponential, _) => {
                    bytes.iter().map(|&b| b.into()).collect()
                }
                (_, 4) if signed => bytes.iter().map(|&b| (b as i8).into()).collect(),
                (_, 4) => bytes.iter().map(|&b| b.into()).collect(),
                _ => {
                    let halves = bytes.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b));
                    halves
                        .map(|v| if signed { (v as i16).into() } else { v.into() })
                        .collect()
                }
            }
        };
        let (own, other) = (steps(own), steps(case.expected));
        own.iter()
            .zip(&other)
            .map(|(a, b)| (a - b).abs())
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn lists_that_meshoptimizer_packed() {
        let many = std::env::var_os("PACKED").map(|file| std::fs::read(file).unwrap());
        let file = many
            .as_deref()
            .unwrap_or(include_bytes!("../../tests/packed.bin"));
        let cases = cases(file);
        assert!(cases.len() >= 18);
        let mut others = 0;
        // Bytes and seconds, for each filter and the two ways to pack indices.
        let mut speeds = [(0, 0.0); 7];
        for (i, case) in cases.iter().enumerate() {
            let about = format!(
                "{i}: {:?}, {:?}, {} of {}",
                case.mode, case.filter, case.count, case.stride
            );
            let start = std::time::Instant::now();
            let own = case.unpack(case.packed).expect(&about);
            let seconds = start.elapsed().as_secs_f64();
            let speed = &mut speeds[match case.mode {
                Mode::Attributes => case.filter as usize,
                other => 4 + other as usize,
            }];
            *speed = (speed.0 + own.len(), speed.1 + seconds);
            assert_eq!(own.len(), case.expected.len(), "{about}");
            let distance = distance(case, &own);
            // Halves are rounded to one of both sides, and numbers with a point aren't the same everywhere.
            let most = i32::from(!matches!(case.filter, Filter::None | Filter::Exponential));
            assert!(distance <= most, "{about}: {distance}");
            others += i32::from(own != case.expected);
        }
        println!("{} lists, {others} rounded in another way", cases.len());
        let names = FILTERS.map(|filter| format!("{filter:?}"));
        let names = names
            .into_iter()
            .chain(["Triangles", "Indices"].map(str::to_owned));
        for (name, (bytes, seconds)) in names.zip(speeds) {
            println!("{name}: {:.0} MB/s", bytes as f64 / seconds / 1e6);
        }
    }

    #[test]
    fn damaged_lists() {
        let cases = cases(include_bytes!("../../tests/packed.bin"));
        let mut state = 7_u32;
        let mut below = |n: usize| {
            state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (state >> 8) as usize % n
        };
        for case in &cases {
            // Whatever is missing or too much is noticed.
            for length in 0..case.packed.len() {
                assert_eq!(case.unpack(&case.packed[..length]), None, "{length}");
            }
            assert_eq!(case.unpack(&[case.packed, &[0]].concat()), None);
            for _ in 0..300 {
                let mut packed = case.packed.to_vec();
                for _ in 0..=below(3) {
                    let at = below(packed.len());
                    packed[at] = [0, 255, below(256) as u8][below(3)];
                }
                if let Some(out) = case.unpack(&packed) {
                    assert_eq!(out.len(), case.expected.len());
                }
            }
            for (count, stride) in [
                (case.count + 3, case.stride),
                (0, case.stride),
                (case.count, 0),
                (case.count, 3),
                (case.count, 260),
            ] {
                let own = unpack(case.packed, count, stride, case.mode, case.filter);
                // An empty block at the end has no bytes of its own if nothing differs.
                assert!(own.is_none_or(|out| out.len() == count * stride));
            }
        }
    }
}
