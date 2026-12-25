//! The fixed shaders for Vulkan, which `ci/spirv.py` makes and packs.

/// The words that all of them begin with: that it is SPIR-V, and version 1.3 of it.
const HEAD: [u32; 2] = [0x0723_0203, 0x0001_0300];

/// Before everything else, there is a hash of the texts.
const HASH: usize = 8;

/// Bytes that are read from the start.
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn take(&mut self, count: usize) -> &'a [u8] {
        let (first, rest) = self.0.split_at(count.min(self.0.len()));
        self.0 = rest;
        first
    }

    /// A number with seven bits in each byte, the lowest first. The highest bit says that there are more.
    fn number(&mut self) -> u64 {
        let mut value = 0;
        for shift in (0..).step_by(7) {
            let byte = self.take(1).first().copied().unwrap_or_default();
            value |= u64::from(byte & 127) << shift;
            if byte < 128 {
                break;
            }
        }
        value
    }

    /// One that counts something.
    fn count(&mut self) -> usize {
        self.number() as usize
    }
}

/// The bytes with those that were left out because they were there before.
fn repeated(mut packed: Bytes) -> Vec<u8> {
    let size = packed.count();
    let mut out = Vec::with_capacity(size);
    loop {
        // Some that are new, and then how many to repeat, and how far back they are.
        let count = packed.count();
        out.extend(packed.take(count));
        if out.len() >= size || packed.0.is_empty() {
            return out;
        }
        let (count, back) = (packed.count() + 4, packed.count());
        // They may be the ones that are written here.
        for i in out.len() - back..out.len() - back + count {
            out.push(out[i]);
        }
    }
}

/// All modules of a file.
pub(super) fn unpack(file: &[u8]) -> Vec<Vec<u32>> {
    let all = repeated(Bytes(file.get(HASH..).unwrap_or_default()));
    let mut all = Bytes(&all);
    let mut modules = Vec::new();
    while !all.0.is_empty() {
        let (count, names) = (all.count(), all.number() as u32);
        let mut words = Vec::with_capacity(5 + count);
        words.extend([HEAD[0], HEAD[1], 0, names, 0]);
        let mut last = 0_u32;
        while words.len() < 5 + count {
            // The number of an instruction, and how many words it has.
            let first = all.count();
            let length = match first & 7 {
                7 => all.count(),
                length => length,
            };
            words.push((length << 16 | first >> 3) as u32);
            let start = words.len();
            for _ in 1..length {
                let value = all.number();
                // A number itself, or how far it is behind the last new name. The odd ones of these are below zero.
                let far = (value >> 2) as u32 ^ 0_u32.wrapping_sub((value >> 1 & 1) as u32);
                words.push(match value & 1 {
                    0 => (value >> 1) as u32,
                    _ => last.wrapping_sub(far),
                });
            }
            for &word in &words[start..] {
                // New names count up. Two may be skipped, where a type is new, too.
                if word < names && last < word && word < last + 3 {
                    last = word;
                }
            }
        }
        modules.push(words);
    }
    modules
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hash FNV-1a.
    fn hash(texts: &[&str]) -> [u8; HASH] {
        let bytes = texts.iter().flat_map(|text| text.bytes());
        let add = |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        bytes.fold(0xcbf2_9ce4_8422_2325, add).to_le_bytes()
    }

    #[test]
    fn the_shaders_are_those_of_the_texts() {
        let texts = [
            include_str!("../../../../ci/spirv.py"),
            include_str!("../shaders/quad.vert"),
            include_str!("../shaders/quad.frag"),
            include_str!("../shaders/blur.vert"),
            include_str!("../shaders/blur.frag"),
        ];
        check(include_bytes!("../shaders/packed.spv"), 5, &texts);
    }

    #[test]
    fn those_of_tests_are_too() {
        let texts = [
            include_str!("../../../../ci/spirv.py"),
            include_str!("../../tests/shaders/space.vert"),
            include_str!("../../tests/shaders/space.frag"),
            include_str!("../../tests/shaders/full.vert"),
            include_str!("../../tests/shaders/full.frag"),
            include_str!("../../tests/shaders/sign.frag"),
            include_str!("../../tests/shaders/sides.vert"),
            include_str!("../../tests/shaders/sides.frag"),
            include_str!("../../tests/shaders/shapes.vert"),
            include_str!("../../tests/shaders/shapes.frag"),
        ];
        check(include_bytes!("../../tests/shaders/packed.spv"), 10, &texts);
    }

    fn check(file: &[u8], count: usize, texts: &[&str]) {
        assert!(
            file[..HASH] == hash(texts),
            "ci/spirv.py has to run again, because a text or the program has changed"
        );
        let modules = unpack(file);
        assert_eq!(modules.len(), count);
        for words in modules {
            // All instructions together have as many words as there are, and the last one ends a function.
            let (mut at, mut last) = (5, 0);
            while at < words.len() {
                (at, last) = (at + (words[at] >> 16) as usize, words[at] & 0xffff);
            }
            assert_eq!((at, last), (words.len(), 56));
        }
    }

    /// Numbers of every size, also those that the shaders of today don't have.
    #[test]
    fn numbers_with_many_bytes() {
        let mut bytes = Bytes(&[5, 0x80, 1, 0xff, 0xff, 0xff, 0xff, 0x7f, 9]);
        let all = [bytes.number(), bytes.number(), bytes.number()];
        assert_eq!(all, [5, 128, (1 << 35) - 1]);
        assert_eq!(bytes.take(3), [9]);
        assert_eq!(bytes.number(), 0);
    }
}
