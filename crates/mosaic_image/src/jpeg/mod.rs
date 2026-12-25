//! JPEG: baseline and progressive, with 8 bits per sample.

mod entropy;
mod idct;
mod output;

use std::sync::Arc;

use crate::exif::{Orientation, orientation};
use crate::icc::Convert;
use crate::sink::{Meta, Sink, stored_target};
use crate::{Error, Format, Info, Options, Pixels, be16, check_size, filled};
use entropy::{
    Bits, Block, Code, Extent, Refinement, ZIGZAG, read_block, read_progressive_ac,
    read_progressive_dc, refine_progressive_ac,
};
use output::{Colors, Output, Shape, scaled};

/// The segments of a file, up to where the compressed data starts.
#[derive(Clone)]
struct Segments<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Segments<'a> {
    /// The next marker and its data, or `None` at the end of the file.
    fn next(&mut self) -> Option<(u8, &'a [u8])> {
        // Between segments there may be any number of 0xff, and in practice also other bytes.
        let marker = loop {
            self.at += self.bytes.get(self.at..)?.iter().position(|&b| b == 0xff)? + 1;
            match *self.bytes.get(self.at)? {
                0 | 0xff => {}
                marker => break marker,
            }
        };
        self.at += 1;
        if matches!(marker, 0x01 | 0xd0..=0xd9) {
            return Some((marker, &[]));
        }
        let len = usize::from(be16(self.bytes, self.at)?);
        let start = self.at + 2;
        let end = (self.at + len.max(2)).min(self.bytes.len());
        self.at = end;
        Some((marker, self.bytes.get(start..end)?))
    }
}

struct Component {
    id: u8,
    /// Sampling factors.
    h: usize,
    v: usize,
    /// Which quantization table it uses, and that table when its first scan came.
    table: usize,
    quant: Option<[u16; 64]>,
    /// The last first coefficient.
    last: i16,
    /// Blocks per row and column, with those that fill up the last units.
    blocks: (usize, usize),
    /// Blocks per row and column that contain something of the picture.
    used: (usize, usize),
    /// All coefficients, when they arrive in several scans.
    stored: Vec<Block>,
}

struct Frame {
    width: u32,
    height: u32,
    progressive: bool,
    components: Vec<Component>,
    largest: (usize, usize),
    /// Units per row and column. A unit has some blocks of each component.
    units: (usize, usize),
}

impl Frame {
    fn read(marker: u8, data: &[u8]) -> Result<Frame, Error> {
        if !matches!(marker, 0xc0..=0xc2) {
            return Err(Error::Unsupported(
                "lossless, hierarchical and arithmetically coded JPEG",
            ));
        }
        let head: &[u8; 6] = data.first_chunk().ok_or(Error::Truncated)?;
        if head[0] != 8 {
            return Err(Error::Unsupported("JPEG with other than 8 bits per sample"));
        }
        let (height, width) = (
            u32::from(be16(head, 1).unwrap_or(0)),
            u32::from(be16(head, 3).unwrap_or(0)),
        );
        if width == 0 || height == 0 {
            return Err(Error::Corrupt("the size is zero"));
        }
        let count = usize::from(head[5]);
        if !matches!(count, 1 | 3 | 4) {
            return Err(Error::Unsupported("JPEG with this number of components"));
        }
        let list = data.get(6..6 + count * 3).ok_or(Error::Truncated)?;
        let mut components = Vec::with_capacity(count);
        for &[id, factors, table] in list.as_chunks::<3>().0 {
            // With one component the factors mean nothing.
            let (h, v) = if count == 1 {
                (1, 1)
            } else {
                (usize::from(factors >> 4), usize::from(factors & 15))
            };
            if !(1..=4).contains(&h) || !(1..=4).contains(&v) || table > 3 {
                return Err(Error::Corrupt("the frame header has wrong numbers"));
            }
            components.push(Component {
                id,
                h,
                v,
                table: usize::from(table),
                quant: None,
                last: 0,
                blocks: (0, 0),
                used: (0, 0),
                stored: Vec::new(),
            });
        }
        let h_max = components.iter().map(|c| c.h).max().unwrap_or(1);
        let v_max = components.iter().map(|c| c.v).max().unwrap_or(1);
        let units = (
            (width as usize).div_ceil(8 * h_max),
            (height as usize).div_ceil(8 * v_max),
        );
        for c in &mut components {
            c.blocks = (units.0 * c.h, units.1 * c.v);
            c.used = (
                (width as usize * c.h).div_ceil(h_max).div_ceil(8),
                (height as usize * c.v).div_ceil(v_max).div_ceil(8),
            );
        }
        Ok(Frame {
            width,
            height,
            progressive: marker == 0xc2,
            components,
            largest: (h_max, v_max),
            units,
        })
    }
}

/// What the segments before the pixels say.
#[derive(Default)]
struct Headers<'a> {
    jfif: bool,
    /// The color transformation in the segment that Adobe programs write.
    adobe: Option<u8>,
    /// The first one counts.
    orientation: Option<Orientation>,
    /// Parts of a color profile with their numbers, from 1, and how many there are.
    profile: Vec<(u8, u8, &'a [u8])>,
}

impl<'a> Headers<'a> {
    fn read(&mut self, marker: u8, data: &'a [u8]) {
        match marker {
            0xe0 if data.starts_with(b"JFIF\0") => self.jfif = true,
            0xe1 if data.starts_with(b"Exif\0") => {
                self.orientation.get_or_insert_with(|| orientation(data));
            }
            0xe2 => {
                if let Some([number, all, part @ ..]) = data.strip_prefix(b"ICC_PROFILE\0")
                    && self.profile.len() < 256
                {
                    self.profile.push((*number, *all, part));
                }
            }
            0xee if data.starts_with(b"Adobe") => self.adobe = data.get(11).copied(),
            _ => {}
        }
    }

    fn colors(&self, components: &[Component]) -> Colors {
        let ids: Vec<u8> = components.iter().map(|c| c.id).collect();
        match (components.len(), self.adobe) {
            (1, _) => Colors::Gray,
            (3, _) if self.jfif => Colors::Ycc,
            (3, Some(0)) => Colors::Rgb,
            (3, None) if ids == *b"RGB" => Colors::Rgb,
            (3, _) => Colors::Ycc,
            (_, None | Some(0)) => Colors::Cmyk,
            _ => Colors::Ycck,
        }
    }

    fn meta(&self, colors: Colors) -> Meta {
        let mut convert = None;
        let is_good = self
            .profile
            .iter()
            .all(|(n, all, _)| (1..=*all).contains(n));
        if matches!(colors, Colors::Ycc | Colors::Rgb | Colors::Gray)
            && is_good
            && !self.profile.is_empty()
        {
            let mut profile = Vec::new();
            for wanted in 1..=255 {
                for (_, _, part) in self.profile.iter().filter(|(n, ..)| *n == wanted) {
                    profile.extend_from_slice(part);
                }
            }
            convert = Convert::from_profile(&profile, colors == Colors::Gray).map(Arc::new);
        }
        Meta {
            orientation: self.orientation.unwrap_or_default(),
            convert,
            opaque: true,
        }
    }
}

pub(crate) fn probe(bytes: &[u8]) -> Option<Info> {
    let mut segments = Segments { bytes, at: 2 };
    let mut headers = Headers::default();
    let mut frame = None;
    // The orientation may come after the frame header, but not after the start of the pixels.
    loop {
        match segments.next() {
            Some((marker @ (0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf), data)) => {
                frame = Some(Frame::read(marker, data).ok()?);
            }
            Some((0xd9 | 0xda, _)) | None => break,
            Some((marker, data)) => headers.read(marker, data),
        }
    }
    let frame = frame?;
    let orientation = headers.orientation.unwrap_or_default();
    let (width, height) = orientation.turn((frame.width, frame.height));
    Some(Info {
        format: Format::Jpeg,
        width,
        height,
        has_alpha: false,
        frames: 1,
        orientation,
    })
}

/// Tables and settings that segments between scans change.
#[derive(Default)]
struct Tables {
    /// In the order in which coefficients are stored.
    quant: [Option<[u16; 64]>; 4],
    /// For first coefficients.
    dc: [Option<Box<Code>>; 4],
    /// For the others.
    ac: [Option<Box<Code>>; 4],
    /// Units between restart markers, or 0.
    restart: usize,
}

impl Tables {
    fn read_quant(&mut self, mut data: &[u8]) -> Result<(), Error> {
        while let Some((&head, rest)) = data.split_first() {
            let len = if head >> 4 == 0 { 64 } else { 128 };
            let values = rest.get(..len).ok_or(Error::Truncated)?;
            let table = self
                .quant
                .get_mut(usize::from(head & 15))
                .ok_or(WRONG_TABLE)?;
            *table = Some(std::array::from_fn(|i| {
                if len == 64 {
                    u16::from(values[i])
                } else {
                    be16(values, i * 2).unwrap_or(0)
                }
            }));
            data = &rest[len..];
        }
        Ok(())
    }

    fn read_codes(&mut self, mut data: &[u8]) -> Result<(), Error> {
        while let Some((&head, rest)) = data.split_first() {
            let counts: &[u8; 16] = rest.first_chunk().ok_or(Error::Truncated)?;
            let len = counts.iter().map(|&n| usize::from(n)).sum::<usize>();
            if len > 256 {
                return Err(WRONG_TABLE);
            }
            let symbols = rest.get(16..16 + len).ok_or(Error::Truncated)?;
            let tables = if head >> 4 == 0 {
                &mut self.dc
            } else {
                &mut self.ac
            };
            *tables.get_mut(usize::from(head & 15)).ok_or(WRONG_TABLE)? =
                Some(Code::new(counts, symbols)?);
            data = &rest[16 + len..];
        }
        Ok(())
    }

    /// Adds the standard tables where a scan uses some that the file doesn't have.
    fn complete(&mut self, scan: &Scan) -> Result<(), Error> {
        let is_missing = |tables: &[Option<Box<Code>>; 4], i: usize| i < 2 && tables[i].is_none();
        let mut used = scan.components.iter();
        if used.any(|&(_, dc, ac)| is_missing(&self.dc, dc) || is_missing(&self.ac, ac)) {
            let mut all = Tables::default();
            all.read_codes(&STANDARD)?;
            for (own, standard) in [(&mut self.dc, all.dc), (&mut self.ac, all.ac)] {
                for (own, standard) in own.iter_mut().zip(standard) {
                    *own = own.take().or(standard);
                }
            }
        }
        Ok(())
    }
}

/// The example tables of the standard, Annex K, as in a file. Single pictures of a video (Motion JPEG) use them without having them.
const STANDARD: [u8; 416] = [
    0, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 16, 0,
    2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125, 1, 2, 3, 0, 4, 17, 5, 18, 33, 49, 65, 6, 19, 81,
    97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82, 209, 240, 36, 51, 98, 114,
    130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54, 55, 56, 57, 58, 67, 68, 69,
    70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115,
    116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148, 149,
    150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181, 182,
    183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214, 215,
    216, 217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 241, 242, 243, 244, 245, 246,
    247, 248, 249, 250, 1, 0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7,
    8, 9, 10, 11, 17, 0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119, 0, 1, 2, 3, 17, 4, 5, 33,
    49, 6, 18, 65, 81, 7, 97, 113, 19, 34, 50, 129, 8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82,
    240, 21, 98, 114, 209, 10, 22, 36, 52, 225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53,
    54, 55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100,
    101, 102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134,
    135, 136, 137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167,
    168, 169, 170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200,
    201, 202, 210, 211, 212, 213, 214, 215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232, 233,
    234, 242, 243, 244, 245, 246, 247, 248, 249, 250,
];

const WRONG_TABLE: Error = Error::Corrupt("a table has wrong numbers");
const WRONG_SCAN: Error = Error::Corrupt("a scan header has wrong numbers");

/// The header of a scan.
struct Scan {
    /// Components with their tables for first and other coefficients.
    components: Vec<(usize, usize, usize)>,
    refinement: Refinement,
}

impl Scan {
    fn read(data: &[u8], frame: &Frame) -> Result<Scan, Error> {
        let count = usize::from(*data.first().ok_or(Error::Truncated)?);
        let list = data.get(1..1 + count * 2).ok_or(Error::Truncated)?;
        let tail: &[u8; 3] = data[1 + count * 2..]
            .first_chunk()
            .ok_or(Error::Truncated)?;
        let mut components = Vec::with_capacity(count);
        for &[id, tables] in list.as_chunks::<2>().0 {
            // Some files have the same name for several.
            let is_new = |i| components.iter().all(|c: &(usize, usize, usize)| c.0 != i);
            let mut all = frame.components.iter().enumerate();
            let index = all
                .position(|(i, c)| c.id == id && is_new(i))
                .ok_or(WRONG_SCAN)?;
            let (dc, ac) = (usize::from(tables >> 4), usize::from(tables & 15));
            if dc > 3 || ac > 3 {
                return Err(WRONG_SCAN);
            }
            components.push((index, dc, ac));
        }
        let mut refinement = Refinement {
            from: 0,
            to: 63,
            low: 0,
            first: true,
        };
        if frame.progressive {
            let (from, to, low) = (
                usize::from(tail[0]),
                usize::from(tail[1]),
                u32::from(tail[2] & 15),
            );
            // First coefficients have scans of their own, and only those can have several components.
            if from > to || to > 63 || low > 13 || (from == 0 && to != 0) || (from > 0 && count > 1)
            {
                return Err(WRONG_SCAN);
            }
            refinement = Refinement {
                from,
                to,
                low,
                first: tail[2] >> 4 == 0,
            };
        }
        if components.is_empty() {
            Err(WRONG_SCAN)
        } else {
            Ok(Scan {
                components,
                refinement,
            })
        }
    }
}

pub(crate) fn decode(bytes: &[u8], options: &Options) -> Result<Pixels, Error> {
    let mut segments = Segments { bytes, at: 2 };
    let mut headers = Headers::default();
    let mut tables = Tables::default();
    let mut frame: Option<Frame> = None;
    let mut scans = 0;
    // Files with very many scans that say almost nothing would take very long. Real ones have about ten.
    let mut budget = 0;
    loop {
        match segments.next() {
            Some((0xc4, data)) => tables.read_codes(data)?,
            Some((0xdb, data)) => tables.read_quant(data)?,
            Some((0xdd, data)) => tables.restart = usize::from(be16(data, 0).unwrap_or(0)),
            Some((marker @ (0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf), data)) => {
                if frame.is_some() {
                    return Err(Error::Corrupt("there are two frame headers"));
                }
                let new = Frame::read(marker, data)?;
                check_size(new.width, new.height, options)?;
                frame = Some(new);
            }
            Some((0xda, data)) => {
                let frame = frame
                    .as_mut()
                    .ok_or(Error::Corrupt("the frame header is missing"))?;
                let scan = Scan::read(data, frame)?;
                for &(index, ..) in &scan.components {
                    let c = &mut frame.components[index];
                    c.quant = c.quant.or(tables.quant[c.table]);
                }
                tables.complete(&scan)?;
                let mut bits = Bits::new(bytes, segments.at);
                if scans == 0
                    && !frame.progressive
                    && scan.components.len() == frame.components.len()
                {
                    let (mut output, mut sink) = start_output(frame, &headers, options)?;
                    read_scan(
                        frame,
                        &scan,
                        &tables,
                        &mut bits,
                        Some((&mut output, &mut sink)),
                    )?;
                    return sink.finish();
                }
                if scans == 0 {
                    let blocks = frame.components.iter().map(|c| c.blocks.0 * c.blocks.1);
                    let all: usize = blocks.sum();
                    // Every block takes at least a bit. This stops tiny files from asking for a lot of memory.
                    if all / 8 > bytes.len() {
                        return Err(Error::Truncated);
                    }
                    budget = all * 64;
                    for c in &mut frame.components {
                        c.stored = filled(c.blocks.0 * c.blocks.1, [0; 64])?;
                    }
                }
                let work: usize = scan
                    .components
                    .iter()
                    .map(|&(index, ..)| frame.components[index].blocks)
                    .map(|(across, down)| across * down)
                    .sum();
                // Refining looks at every coefficient of every block, however little there is to read. A file that refines all
                // of them three times, which is more than programs do, takes half of what there is.
                let Refinement {
                    from, to, first, ..
                } = scan.refinement;
                let each = if first { 1 } else { 1 + (to - from) / 8 };
                budget = budget
                    .checked_sub(work.saturating_mul(each))
                    .ok_or(Error::Corrupt("there are too many scans"))?;
                read_scan(frame, &scan, &tables, &mut bits, None)?;
                segments.at = bits.end();
                scans += 1;
            }
            Some((0xd9, _)) | None => break,
            // Not between scans, where `probe` does not look.
            Some((marker, data)) if scans == 0 => headers.read(marker, data),
            Some(_) => {}
        }
    }
    match &frame {
        Some(frame) if frame.components.iter().all(|c| c.quant.is_some()) => {
            let (mut output, mut sink) = start_output(frame, &headers, options)?;
            write_stored(frame, &mut output, &mut sink);
            sink.finish()
        }
        _ => Err(Error::Truncated),
    }
}

/// Decides at which size to decode, and prepares for it.
fn start_output(
    frame: &Frame,
    headers: &Headers<'_>,
    options: &Options,
) -> Result<(Output, Sink), Error> {
    let colors = headers.colors(&frame.components);
    let meta = headers.meta(colors);
    let size = (frame.width, frame.height);
    let (width, height) = stored_target(size.0, size.1, options, meta.orientation);
    // The last halving is left to averaging in linear light, which is better than what the transform does.
    let fits = |scale: &usize| {
        let (w, h) = scaled(size, *scale);
        w >= width.saturating_mul(2) && h >= height.saturating_mul(2)
    };
    let scale = [1, 2, 4].into_iter().find(fits).unwrap_or(8);
    let shapes: Vec<Shape> = frame
        .components
        .iter()
        .map(|c| Shape {
            factors: (c.h, c.v),
            largest: frame.largest,
            blocks: c.blocks.0,
        })
        .collect();
    // The last samples can lie partly outside of the picture.
    let inside = |size: u32| u64::from(size) * scale as u64;
    Ok((
        Output::new(colors, size, &shapes, scale),
        Sink::partly(
            scaled(size, scale),
            (inside(size.0), inside(size.1)),
            options,
            meta,
        )?,
    ))
}

/// Reads the compressed data of a scan, either directly into pixels or into the stored coefficients.
fn read_scan(
    frame: &mut Frame,
    scan: &Scan,
    tables: &Tables,
    bits: &mut Bits<'_>,
    mut output: Option<(&mut Output, &mut Sink)>,
) -> Result<(), Error> {
    const MISSING: Error = Error::Corrupt("a table is missing");
    let Refinement { from, first, .. } = scan.refinement;
    // For each component its tables, and how many blocks of it are in a unit.
    let mut parts = Vec::with_capacity(scan.components.len());
    for &(index, dc, ac) in &scan.components {
        let (dc, ac) = (tables.dc[dc].as_deref(), tables.ac[ac].as_deref());
        let needs_dc = if frame.progressive {
            from == 0 && first
        } else {
            true
        };
        let needs_ac = if frame.progressive { from > 0 } else { true };
        if (needs_dc && dc.is_none()) || (needs_ac && ac.is_none()) {
            return Err(MISSING);
        }
        let c = &mut frame.components[index];
        c.last = 0;
        let quant = c.quant.ok_or(MISSING)?;
        parts.push((
            index,
            dc,
            ac,
            quant,
            if scan.components.len() > 1 {
                (c.h, c.v)
            } else {
                (1, 1)
            },
        ));
    }
    let units = match scan.components[..] {
        [(index, ..)] => frame.components[index].used,
        _ => frame.units,
    };

    let mut skip = 0;
    let mut until_restart = tables.restart;
    for unit_y in 0..units.1 {
        if let Some((output, _)) = &mut output {
            output.begin_row();
        }
        for unit_x in 0..units.0 {
            if tables.restart > 0 {
                if until_restart == 0 {
                    bits.restart()?;
                    frame.components.iter_mut().for_each(|c| c.last = 0);
                    skip = 0;
                    until_restart = tables.restart;
                }
                until_restart -= 1;
            }
            for (index, dc, ac, quant, (h, v)) in &parts {
                let c = &mut frame.components[*index];
                for y in 0..*v {
                    for x in 0..*h {
                        let column = unit_x * h + x;
                        if let (Some((output, _)), Some(dc), Some(ac)) = (&mut output, dc, ac) {
                            let mut block = [0; 64];
                            let extent =
                                read_block(bits, (dc, ac), &mut c.last, quant, &mut block)?;
                            output.put(*index, (column, y), &block, extent);
                            continue;
                        }
                        let block = &mut c.stored[(unit_y * v + y) * c.blocks.0 + column];
                        match (dc, ac) {
                            (Some(dc), Some(ac)) if !frame.progressive => {
                                *block = [0; 64];
                                read_block(bits, (dc, ac), &mut c.last, &[1; 64], block)?;
                            }
                            (dc, _) if from == 0 => {
                                read_progressive_dc(
                                    bits,
                                    *dc,
                                    &mut c.last,
                                    scan.refinement,
                                    block,
                                )?;
                            }
                            (_, Some(ac)) if first => {
                                read_progressive_ac(bits, ac, &mut skip, scan.refinement, block)?;
                            }
                            (_, Some(ac)) => {
                                refine_progressive_ac(bits, ac, &mut skip, scan.refinement, block)?
                            }
                            _ => return Err(MISSING),
                        }
                    }
                }
            }
        }
        if bits.is_past_end() {
            return Err(Error::Truncated);
        }
        if let Some((output, sink)) = &mut output {
            output.end_row(sink);
        }
    }
    Ok(())
}

/// Makes pixels from the coefficients of all scans.
fn write_stored(frame: &Frame, output: &mut Output, sink: &mut Sink) {
    // The tables in the order of the coefficients in a block.
    let quants: Vec<[i16; 64]> = frame
        .components
        .iter()
        .map(|c| {
            let mut table = [0; 64];
            for (value, place) in c.quant.unwrap_or([1; 64]).into_iter().zip(ZIGZAG) {
                table[usize::from(place)] = value as i16;
            }
            table
        })
        .collect();
    for unit_y in 0..frame.units.1 {
        output.begin_row();
        for (index, (c, quant)) in frame.components.iter().zip(&quants).enumerate() {
            let across = c.blocks.0;
            for (i, stored) in c.stored[unit_y * c.v * across..][..c.v * across]
                .iter()
                .enumerate()
            {
                let block: Block = std::array::from_fn(|k| stored[k].wrapping_mul(quant[k]));
                output.put(index, (i % across, i / across), &block, Extent::of(&block));
            }
        }
        output.end_row(sink);
    }
}
