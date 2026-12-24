//! What a file says at its beginning about how its sound is written.

use super::book::Book;
use crate::decode::Error;
use crate::decode::bits::Low;

const DAMAGED: Error = Error::Damaged("the description of its sound makes no sense");

/// The rough shape of the strength of all tones: lines between points.
pub(super) struct Floor {
    /// Which class each group of points has.
    pub groups: Vec<u8>,
    pub classes: Vec<Class>,
    /// How much a step up is.
    pub step: u16,
    /// Where the points are. The first two are both ends.
    pub places: Vec<u16>,
    /// The points in order.
    pub order: Vec<u8>,
    /// For each point the ones before and after it, among those that were written earlier.
    pub neighbors: Vec<(u8, u8)>,
}

/// How a group of points is written.
pub(super) struct Class {
    /// How many points it has.
    pub points: usize,
    /// How many bits of a number say which book is next.
    pub bits: u32,
    /// The book for that number.
    pub master: u8,
    /// The books. Without one, the point is where the line between its neighbors is.
    pub books: Vec<Option<u8>>,
}

/// What is added to the rough shape.
pub(super) struct Residue {
    /// Whether numbers of a group are next to each other, or spread, or go through all channels.
    pub kind: u8,
    pub start: usize,
    pub end: usize,
    /// How many tones have the same class.
    pub part: usize,
    /// The book that says the classes.
    pub book: u8,
    /// How many classes there are.
    pub count: usize,
    /// For each class a book for each of eight rounds.
    pub books: Vec<[Option<u8>; 8]>,
}

/// How the channels are written.
pub(super) struct Mapping {
    /// Pairs of channels of which one is the louder and the other the difference.
    pub pairs: Vec<(u8, u8)>,
    /// Which part each channel belongs to.
    pub parts: Vec<u8>,
    /// The floor and the residue of each part.
    pub ways: Vec<(u8, u8)>,
}

/// Everything.
pub(super) struct Setup {
    pub books: Vec<Book>,
    pub floors: Vec<Floor>,
    pub residues: Vec<Residue>,
    pub mappings: Vec<Mapping>,
    /// Whether a block is long, and its mapping.
    pub modes: Vec<(bool, u8)>,
}

/// How many bits a number has.
pub(super) fn bits_of(number: u32) -> u32 {
    32 - number.leading_zeros()
}

impl Setup {
    pub fn read(packet: &[u8], channels: u8) -> Result<Self, Error> {
        let mut bits = Low::new(packet.get(7..).ok_or(DAMAGED)?);
        let bits = &mut bits;
        let mut room = super::book::MOST;
        let count = bits.bits(8) + 1;
        let books = (0..count)
            .map(|_| Book::read(bits, &mut room))
            .collect::<Result<Vec<_>, _>>()?;
        // Something that was never used.
        for _ in 0..=bits.bits(6) {
            if bits.bits(16) != 0 {
                return Err(DAMAGED);
            }
        }
        let count = bits.bits(6) + 1;
        let floors = (0..count)
            .map(|_| Floor::read(bits, &books))
            .collect::<Result<Vec<_>, _>>()?;
        let count = bits.bits(6) + 1;
        let residues = (0..count)
            .map(|_| Residue::read(bits, &books))
            .collect::<Result<Vec<_>, _>>()?;
        let count = bits.bits(6) + 1;
        let read = |_| Mapping::read(bits, channels, floors.len(), residues.len());
        let mappings = (0..count).map(read).collect::<Result<Vec<_>, _>>()?;
        let count = bits.bits(6) + 1;
        let mut modes = Vec::new();
        for _ in 0..count {
            let is_long = bits.bit();
            let nothing = bits.bits(32);
            let mapping = bits.bits(8);
            if nothing != 0 || mapping as usize >= mappings.len() {
                return Err(DAMAGED);
            }
            modes.push((is_long, mapping as u8));
        }
        if !bits.bit() || bits.is_over() {
            return Err(DAMAGED);
        }
        Ok(Self {
            books,
            floors,
            residues,
            mappings,
            modes,
        })
    }
}

/// Reads the number of a book, which has to exist.
fn book(bits: &mut Low, books: &[Book]) -> Result<u8, Error> {
    let book = bits.bits(8) as u8;
    if usize::from(book) < books.len() {
        Ok(book)
    } else {
        Err(DAMAGED)
    }
}

impl Floor {
    fn read(bits: &mut Low, books: &[Book]) -> Result<Self, Error> {
        match bits.bits(16) {
            // Only the first encoders wrote these, before the format was finished.
            0 => return Err(Error::Unsupported),
            1 => {}
            _ => return Err(DAMAGED),
        }
        let count = bits.bits(5);
        let groups: Vec<u8> = (0..count).map(|_| bits.bits(4) as u8).collect();
        let count = groups.iter().max().map_or(0, |class| class + 1);
        let mut classes = Vec::new();
        for _ in 0..count {
            let points = bits.bits(3) as usize + 1;
            let choices = bits.bits(2);
            let master = if choices > 0 { book(bits, books)? } else { 0 };
            let mut list = Vec::new();
            for _ in 0..1 << choices {
                let book = bits.bits(8).checked_sub(1);
                if book.is_some_and(|book| book as usize >= books.len()) {
                    return Err(DAMAGED);
                }
                list.push(book.map(|book| book as u8));
            }
            classes.push(Class {
                points,
                bits: choices,
                master,
                books: list,
            });
        }
        let step = bits.bits(2) as u16 + 1;
        let size = bits.bits(4);
        let mut places = vec![0, 1 << size];
        for group in &groups {
            for _ in 0..classes[usize::from(*group)].points {
                places.push(bits.bits(size) as u16);
            }
        }
        let mut order: Vec<u8> = (0..places.len().min(256)).map(|i| i as u8).collect();
        order.sort_by_key(|i| places[usize::from(*i)]);
        let is_same = |pair: &[u8]| places[usize::from(pair[0])] == places[usize::from(pair[1])];
        if places.len() > 65 || order.windows(2).any(is_same) {
            return Err(DAMAGED);
        }
        let neighbors = (0..places.len()).map(|i| {
            let before = (0..i)
                .filter(|j| places[*j] < places[i])
                .max_by_key(|j| places[*j]);
            let after = (0..i)
                .filter(|j| places[*j] > places[i])
                .min_by_key(|j| places[*j]);
            (before.unwrap_or(0) as u8, after.unwrap_or(0) as u8)
        });
        Ok(Self {
            neighbors: neighbors.collect(),
            groups,
            classes,
            step,
            places,
            order,
        })
    }
}

impl Residue {
    fn read(bits: &mut Low, books: &[Book]) -> Result<Self, Error> {
        let kind = bits.bits(16);
        let start = bits.bits(24) as usize;
        let end = bits.bits(24) as usize;
        let part = bits.bits(24) as usize + 1;
        let count = bits.bits(6) as usize + 1;
        let class_book = book(bits, books)?;
        let mut rounds = Vec::new();
        for _ in 0..count {
            let low = bits.bits(3);
            let high = if bits.bit() { bits.bits(5) } else { 0 };
            rounds.push(high << 3 | low);
        }
        let mut lists = Vec::new();
        for rounds in rounds {
            let mut list = [None; 8];
            for (round, place) in list.iter_mut().enumerate() {
                if rounds >> round & 1 != 0 {
                    let book = book(bits, books)?;
                    let Book { dimensions, .. } = books[usize::from(book)];
                    if !books[usize::from(book)].has_numbers() || !part.is_multiple_of(dimensions) {
                        return Err(DAMAGED);
                    }
                    *place = Some(book);
                }
            }
            lists.push(list);
        }
        if kind > 2 || end < start {
            return Err(DAMAGED);
        }
        Ok(Self {
            kind: kind as u8,
            start,
            end,
            part,
            book: class_book,
            count,
            books: lists,
        })
    }
}

impl Mapping {
    fn read(bits: &mut Low, channels: u8, floors: usize, residues: usize) -> Result<Self, Error> {
        if bits.bits(16) != 0 {
            return Err(DAMAGED);
        }
        let count = if bits.bit() { bits.bits(4) + 1 } else { 1 };
        let mut pairs = Vec::new();
        if bits.bit() {
            let size = bits_of(u32::from(channels) - 1);
            for _ in 0..=bits.bits(8) {
                let (loud, other) = (bits.bits(size) as u8, bits.bits(size) as u8);
                if loud == other || loud >= channels || other >= channels {
                    return Err(DAMAGED);
                }
                pairs.push((loud, other));
            }
        }
        if bits.bits(2) != 0 {
            return Err(DAMAGED);
        }
        let mut parts = vec![0; usize::from(channels)];
        if count > 1 {
            for part in &mut parts {
                *part = bits.bits(4) as u8;
                if u32::from(*part) >= count {
                    return Err(DAMAGED);
                }
            }
        }
        let mut ways = Vec::new();
        for _ in 0..count {
            bits.bits(8);
            let (floor, residue) = (bits.bits(8) as u8, bits.bits(8) as u8);
            if usize::from(floor) >= floors || usize::from(residue) >= residues {
                return Err(DAMAGED);
            }
            ways.push((floor, residue));
        }
        Ok(Self { pairs, parts, ways })
    }
}
