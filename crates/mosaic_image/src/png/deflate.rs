//! Compression to zlib data (RFC 1950 and 1951): hash chains with lazy matching, and codes made for each block.

use crate::Error;

const WINDOW: usize = 32 * 1024;
const MIN_MATCH: usize = 4;
const MAX_MATCH: usize = 258;
/// How many earlier places are tried, and the length at which the search is content.
const TRIES: usize = 48;
const GOOD_ENOUGH: usize = 130;
/// Symbols per block. Smaller blocks adapt better, larger ones need fewer descriptions of codes.
const BLOCK: usize = 24 * 1024;

/// Compresses `data`.
pub(super) fn compress(data: &[u8]) -> Result<Vec<u8>, Error> {
    let mut out = Writer {
        out: vec![0x78, 0x9c],
        buffer: 0,
        count: 0,
    };
    let mut matches = Matches {
        data,
        head: vec![0; 1 << HASH_BITS],
        previous: vec![0; WINDOW],
    };
    let mut block = Block::new();
    let mut at = 0;
    let mut start = 0;
    let mut found = matches.find(0, MIN_MATCH - 1);
    while at < data.len() {
        // A match is only used when the next position has no longer one.
        let next = if found.0 < GOOD_ENOUGH {
            matches.find(at + 1, found.0)
        } else {
            (0, 0)
        };
        if found.0 >= MIN_MATCH && next.0 <= found.0 {
            block.copy(found.0, found.1);
            let end = at + found.0;
            for i in at + if found.0 < GOOD_ENOUGH { 2 } else { 1 }..end {
                matches.insert(i);
            }
            at = end;
            found = matches.find(at, MIN_MATCH - 1);
        } else {
            block.literal(data[at]);
            at += 1;
            found = next;
        }
        if block.symbols.len() >= BLOCK || at >= data.len() {
            // It is never larger than without compression, apart from headers.
            let room = out.out.try_reserve(at - start + 1024);
            room.map_err(|_| Error::OutOfMemory)?;
            block.write(&mut out, &data[start..at], at >= data.len());
            start = at;
        }
    }
    if data.is_empty() {
        block.write(&mut out, &[], true);
    }
    out.align();
    out.out.extend(adler32(data).to_be_bytes());
    Ok(out.out)
}

const HASH_BITS: u32 = 15;

/// Finds earlier places with the same bytes.
struct Matches<'a> {
    data: &'a [u8],
    /// For each hash of four bytes, one more than the last place that has it.
    head: Vec<u32>,
    /// For each place in the window, one more than the previous place with the same hash.
    previous: Vec<u32>,
}

impl Matches<'_> {
    fn four(&self, at: usize) -> Option<u32> {
        Some(u32::from_le_bytes(*self.data.get(at..)?.first_chunk()?))
    }

    /// Remembers a place, and returns the last one with the same hash.
    fn insert(&mut self, at: usize) -> usize {
        let Some(bytes) = self.four(at) else { return 0 };
        let hash = (bytes.wrapping_mul(0x9e37_79b1) >> (32 - HASH_BITS)) as usize;
        let last = std::mem::replace(&mut self.head[hash], at as u32 + 1);
        self.previous[at % WINDOW] = last;
        last as usize
    }

    /// Length and distance of the longest match that is longer than `longer_than`, or zeros. Remembers the place.
    fn find(&mut self, at: usize, longer_than: usize) -> (usize, usize) {
        let mut candidate = self.insert(at);
        let mut best = (0, 0);
        let mut longest = longer_than;
        let here = &self.data[at.min(self.data.len())..];
        let here = &here[..here.len().min(MAX_MATCH)];
        for _ in 0..TRIES {
            if candidate == 0 || candidate - 1 + WINDOW < at || longest >= here.len() {
                break;
            }
            let place = candidate - 1;
            let there = &self.data[place..];
            // Most candidates differ where they would have to be longer.
            if there[longest] == here[longest] {
                let len = common_prefix(here, there);
                if len > longest {
                    longest = len;
                    best = (len, at - place);
                    if len >= GOOD_ENOUGH {
                        break;
                    }
                }
            }
            let next = self.previous[place % WINDOW] as usize;
            if next >= candidate {
                break;
            }
            candidate = next;
        }
        // A short copy from far away takes more bits than its literals.
        if best.0 == MIN_MATCH && best.1 > 8192 {
            (0, 0)
        } else {
            best
        }
    }
}

fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    let (blocks_a, blocks_b) = (a.as_chunks::<8>().0, b.as_chunks::<8>().0);
    let mut len = 0;
    for (x, y) in blocks_a.iter().zip(blocks_b) {
        let difference = u64::from_le_bytes(*x) ^ u64::from_le_bytes(*y);
        if difference != 0 {
            return len + difference.trailing_zeros() as usize / 8;
        }
        len += 8;
    }
    len + a[len..]
        .iter()
        .zip(&b[len..])
        .take_while(|(x, y)| x == y)
        .count()
}

/// Symbols that will be written with the same codes.
struct Block {
    /// A literal, or a distance times 512 plus a length.
    symbols: Vec<u32>,
    lengths: [u32; 286],
    distances: [u32; 30],
}

impl Block {
    fn new() -> Block {
        Block {
            symbols: Vec::with_capacity(BLOCK),
            lengths: [0; 286],
            distances: [0; 30],
        }
    }

    fn literal(&mut self, byte: u8) {
        self.symbols.push(u32::from(byte));
        self.lengths[usize::from(byte)] += 1;
    }

    fn copy(&mut self, len: usize, distance: usize) {
        self.symbols.push((distance as u32) << 9 | len as u32);
        self.lengths[length_symbol(len as u32).0] += 1;
        self.distances[distance_symbol(distance as u32).0] += 1;
    }

    /// Writes the block in the shortest of the three forms, and empties it.
    fn write(&mut self, out: &mut Writer, data: &[u8], last: bool) {
        self.lengths[256] = 1;
        let mut extra = 0;
        for (i, n) in self.lengths[257..].iter().enumerate() {
            extra += n * length_extra(i as u32);
        }
        for (i, n) in self.distances.iter().enumerate() {
            extra += n * distance_extra(i as u32);
        }

        let lengths = code_lengths(&self.lengths, 15);
        let distances = code_lengths(&self.distances, 15);
        let description = Description::new(&lengths, &distances);
        let cost = |lengths: &[u8], distances: &[u8]| {
            let sum = |counts: &[u32], lens: &[u8]| -> u32 {
                counts
                    .iter()
                    .zip(lens)
                    .map(|(n, len)| n * u32::from(*len))
                    .sum()
            };
            sum(&self.lengths, lengths) + sum(&self.distances, distances) + extra
        };
        let mut fixed = [8u8; 288];
        fixed[144..256].fill(9);
        fixed[256..280].fill(7);

        let dynamic_bits = cost(&lengths, &distances) + description.bits;
        let fixed_bits = cost(&fixed, &[5; 30]);
        let stored_bits = (data.len().div_ceil(0xffff).max(1) * 40 + data.len() * 8) as u32;
        if stored_bits < dynamic_bits.min(fixed_bits) {
            write_stored(out, data, last);
        } else if fixed_bits <= dynamic_bits {
            out.put(u32::from(last) | 1 << 1, 3);
            self.write_symbols(out, &fixed, &[5; 30]);
        } else {
            out.put(u32::from(last) | 2 << 1, 3);
            description.write(out);
            self.write_symbols(out, &lengths, &distances);
        }
        self.symbols.clear();
        self.lengths.fill(0);
        self.distances.fill(0);
    }

    fn write_symbols(&self, out: &mut Writer, lengths: &[u8], distances: &[u8]) {
        let (length_codes, distance_codes) = (codes(lengths), codes(distances));
        let put = |out: &mut Writer, codes: &[u16], lens: &[u8], symbol: usize| {
            out.put(u32::from(codes[symbol]), u32::from(lens[symbol]));
        };
        for &s in &self.symbols {
            if s < 256 {
                put(out, &length_codes, lengths, s as usize);
                continue;
            }
            let (symbol, extra) = length_symbol(s & 511);
            put(out, &length_codes, lengths, symbol);
            out.put(extra, length_extra(symbol as u32 - 257));
            let (symbol, extra) = distance_symbol(s >> 9);
            put(out, &distance_codes, distances, symbol);
            out.put(extra, distance_extra(symbol as u32));
        }
        put(out, &length_codes, lengths, 256);
    }
}

fn write_stored(out: &mut Writer, data: &[u8], last: bool) {
    let mut parts = data.chunks(0xffff).peekable();
    while let Some(part) = parts.next() {
        out.put(u32::from(last && parts.peek().is_none()), 3);
        out.align();
        out.out.extend((part.len() as u16).to_le_bytes());
        out.out.extend((!(part.len() as u16)).to_le_bytes());
        out.out.extend(part);
    }
}

fn length_extra(i: u32) -> u32 {
    if i == 28 {
        0
    } else {
        (i / 4).saturating_sub(1)
    }
}

fn distance_extra(i: u32) -> u32 {
    (i / 2).saturating_sub(1)
}

/// The symbol for a length from 3 to 258, and its extra bits.
fn length_symbol(len: u32) -> (usize, u32) {
    if len == 258 {
        return (285, 0);
    }
    let v = len - 3;
    if v < 8 {
        return (257 + v as usize, 0);
    }
    // Four symbols for each power of two.
    let extra = 29 - v.leading_zeros();
    (
        (257 + 4 * extra + (v >> extra)) as usize,
        v & ((1 << extra) - 1),
    )
}

/// The symbol for a distance from 1, and its extra bits.
fn distance_symbol(distance: u32) -> (usize, u32) {
    let v = distance - 1;
    if v < 4 {
        return (v as usize, 0);
    }
    // Two symbols for each power of two.
    let extra = 30 - v.leading_zeros();
    ((2 * extra + (v >> extra)) as usize, v & ((1 << extra) - 1))
}

/// How a block says which codes it uses: lengths with repetitions, themselves coded.
struct Description {
    lengths: usize,
    distances: usize,
    /// Symbol and value of its extra bits.
    symbols: Vec<(u8, u8)>,
    lens: Vec<u8>,
    count: usize,
    bits: u32,
}

const ORDER: [u8; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn repeat_extra(symbol: u8) -> u32 {
    match symbol {
        16 => 2,
        17 => 3,
        18 => 7,
        _ => 0,
    }
}

impl Description {
    fn new(lengths: &[u8], distances: &[u8]) -> Description {
        let used = |lens: &[u8], least: usize| {
            lens.iter()
                .rposition(|&l| l > 0)
                .map_or(least, |i| (i + 1).max(least))
        };
        let (lengths, distances) = (
            &lengths[..used(lengths, 257)],
            &distances[..used(distances, 1)],
        );
        let all: Vec<u8> = lengths.iter().chain(distances).copied().collect();
        let mut symbols = Vec::new();
        for run in all.chunk_by(|a, b| a == b) {
            let (value, mut left) = (run[0], run.len());
            if value == 0 {
                while left >= 11 {
                    let n = left.min(138);
                    symbols.push((18, (n - 11) as u8));
                    left -= n;
                }
                if left >= 3 {
                    symbols.push((17, (left - 3) as u8));
                    left = 0;
                }
            } else {
                symbols.push((value, 0));
                left -= 1;
                while left >= 3 {
                    let n = left.min(6);
                    symbols.push((16, (n - 3) as u8));
                    left -= n;
                }
            }
            symbols.extend(std::iter::repeat_n((value, 0), left));
        }
        let mut counts = [0u32; 19];
        for (symbol, _) in &symbols {
            counts[usize::from(*symbol)] += 1;
        }
        let lens = code_lengths(&counts, 7);
        let count = ORDER
            .iter()
            .rposition(|&i| lens[usize::from(i)] > 0)
            .map_or(4, |i| (i + 1).max(4));
        let bits = 14
            + 3 * count as u32
            + symbols
                .iter()
                .map(|(s, _)| u32::from(lens[usize::from(*s)]) + repeat_extra(*s))
                .sum::<u32>();
        Description {
            lengths: lengths.len(),
            distances: distances.len(),
            symbols,
            lens,
            count,
            bits,
        }
    }

    fn write(&self, out: &mut Writer) {
        out.put(self.lengths as u32 - 257, 5);
        out.put(self.distances as u32 - 1, 5);
        out.put(self.count as u32 - 4, 4);
        for i in &ORDER[..self.count] {
            out.put(u32::from(self.lens[usize::from(*i)]), 3);
        }
        let codes = codes(&self.lens);
        for &(symbol, extra) in &self.symbols {
            out.put(
                u32::from(codes[usize::from(symbol)]),
                u32::from(self.lens[usize::from(symbol)]),
            );
            out.put(u32::from(extra), repeat_extra(symbol));
        }
    }
}

/// Lengths of a Huffman code for symbols that appear this often, none longer than `limit`.
fn code_lengths(counts: &[u32], limit: usize) -> Vec<u8> {
    let mut lens = vec![0u8; counts.len()];
    let mut used: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] > 0).collect();
    if used.len() <= 2 {
        // A code with one symbol still takes a bit.
        for i in used {
            lens[i] = 1;
        }
        return lens;
    }
    // Insertion sort, as there are at most 286. The one of the standard library takes 10 kB of code.
    for i in 1..used.len() {
        let mut at = i;
        while at > 0 && counts[used[at - 1]] > counts[used[at]] {
            used.swap(at - 1, at);
            at -= 1;
        }
    }

    // Join the two rarest until one is left. Leaves come from the sorted list, and joined ones appear in order too.
    let leaves = used.len();
    let mut weights: Vec<u32> = used.iter().map(|&i| counts[i]).collect();
    let mut parents = vec![0; 2 * leaves - 1];
    let (mut leaf, mut inner) = (0, leaves);
    for new in leaves..2 * leaves - 1 {
        let mut weight = 0;
        for _ in 0..2 {
            let take_leaf = leaf < leaves && (inner >= new || weights[leaf] <= weights[inner]);
            let i = if take_leaf { &mut leaf } else { &mut inner };
            weight += weights[*i];
            parents[*i] = new;
            *i += 1;
        }
        weights.push(weight);
    }
    let mut depths = vec![0usize; 2 * leaves - 1];
    let mut per_length = vec![0u32; limit + 1];
    for i in (0..2 * leaves - 2).rev() {
        depths[i] = depths[parents[i]] + 1;
        if i < leaves {
            per_length[depths[i].min(limit)] += 1;
        }
    }
    // Codes that were cut to the limit take too much room. Make space by moving others down.
    let mut room: u32 = (1..=limit).map(|n| per_length[n] << (limit - n)).sum();
    while room > 1 << limit {
        per_length[limit] -= 1;
        for n in (1..limit).rev() {
            if per_length[n] > 0 {
                per_length[n] -= 1;
                per_length[n + 1] += 2;
                break;
            }
        }
        room -= 1;
    }
    let mut symbols = used.iter();
    for n in (1..=limit).rev() {
        for &i in symbols.by_ref().take(per_length[n] as usize) {
            lens[i] = n as u8;
        }
    }
    lens
}

/// The codes for given lengths, with the first bit lowest.
fn codes(lens: &[u8]) -> Vec<u16> {
    let mut next = [0u16; 16];
    let mut code = 0;
    for len in 1..16 {
        code = (code + lens.iter().filter(|&&l| l == len - 1 && l > 0).count() as u16) << 1;
        next[usize::from(len)] = code;
    }
    lens.iter()
        .map(|&len| {
            if len == 0 {
                return 0;
            }
            let code = next[usize::from(len)];
            next[usize::from(len)] += 1;
            code.reverse_bits() >> (16 - len)
        })
        .collect()
}

struct Writer {
    out: Vec<u8>,
    buffer: u64,
    count: u32,
}

impl Writer {
    #[inline]
    fn put(&mut self, value: u32, bits: u32) {
        self.buffer |= u64::from(value) << self.count;
        self.count += bits;
        if self.count >= 32 {
            self.out
                .extend_from_slice(&(self.buffer as u32).to_le_bytes());
            self.buffer >>= 32;
            self.count -= 32;
        }
    }

    fn align(&mut self) {
        let bytes = self.buffer.to_le_bytes();
        self.out
            .extend_from_slice(&bytes[..self.count.div_ceil(8) as usize]);
        self.buffer = 0;
        self.count = 0;
    }
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // The longest run for which `b` fits in 32 bits.
    for part in data.chunks(5552) {
        for &byte in part {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    b << 16 | a
}
