//! The bytes of a file: its two forms, and lists of numbers.

use std::borrow::Cow;

use mosaic_base::json::Json;

use super::packed::{Filter, Mode, unpack};
use crate::Error;

pub(super) type Result<T> = std::result::Result<T, Error>;

/// All that a file may make a program keep in memory. Small files can say that the same bytes are to be used many times.
pub(super) const MOST: usize = 1 << 30;

/// How much of that may be needed only for a while, all of it together. A small file can say that the same numbers are to be
/// read again and again, and that hardly anything comes of them. Making a mesh takes up to six times what stays of it, so
/// files whose numbers are read once never come this far.
const PASSING: u64 = 8 << 30;

/// The most names that an object can have. Looking for one goes through all of them, so files with many would take forever.
const NAMES: usize = 256;

const fn damaged<T>(what: &'static str) -> Result<T> {
    Err(Error::Damaged(what))
}

/// The items of a list, and none if it isn't there.
pub(super) fn list<'a>(j: &'a Json, key: &str) -> &'a [Json] {
    j.get(key).and_then(Json::as_arr).unwrap_or(&[])
}

/// An object in an object, or nothing in it.
pub(super) fn object<'a>(j: &'a Json, key: &str) -> &'a Json {
    j.get(key).unwrap_or(&Json::Null)
}

/// An extension of something, if it has it.
pub(super) fn extension<'a>(j: &'a Json, name: &str) -> Option<&'a Json> {
    object(j, "extensions").get(name)
}

pub(super) fn text<'a>(j: &'a Json, key: &str) -> &'a str {
    j.get(key).and_then(Json::as_str).unwrap_or_default()
}

pub(super) fn flag(j: &Json, key: &str) -> bool {
    matches!(j.get(key), Some(Json::Bool(true)))
}

pub(super) fn finite(j: &Json) -> Option<f32> {
    let Json::Num(v) = j else { return None };
    Some(*v as f32).filter(|v| v.is_finite())
}

/// A number, or another one if it isn't there.
pub(super) fn number(j: &Json, key: &str, other: f32) -> f32 {
    j.get(key).and_then(finite).unwrap_or(other)
}

/// So many numbers, or others if they aren't there.
pub(super) fn numbers<const N: usize>(j: &Json, key: &str, other: [f32; N]) -> [f32; N] {
    let list = list(j, key);
    let mut out = other;
    if list.len() == N {
        for (out, v) in out.iter_mut().zip(list) {
            *out = finite(v).unwrap_or(*out);
        }
    }
    out
}

/// A whole number that isn't negative, if it is there.
pub(super) fn whole(j: &Json, key: &str) -> Result<Option<usize>> {
    let Some(v) = j.get(key) else { return Ok(None) };
    match v.as_i64().and_then(|v| u32::try_from(v).ok()) {
        Some(v) => Ok(Some(v as usize)),
        None => damaged("something is counted with a wrong number"),
    }
}

/// The same, or another one if it isn't there.
pub(super) fn whole_or(j: &Json, key: &str, other: usize) -> Result<usize> {
    Ok(whole(j, key)?.unwrap_or(other))
}

/// The four bytes at a place.
fn word(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes))
}

/// Takes a file apart: its text, and the bytes behind it if it has both in one.
pub(super) fn split(bytes: &[u8]) -> Result<(&[u8], Option<&[u8]>)> {
    if !bytes.starts_with(b"glTF") {
        return Ok((bytes, None));
    }
    if word(bytes, 4) != Some(2) {
        return Err(Error::Unsupported("versions of glTF other than 2".into()));
    }
    let chunk = |at: usize, kind: u32| {
        let length = word(bytes, at)? as usize;
        let from = at.checked_add(8)?;
        let data = bytes.get(from..from.checked_add(length)?)?;
        (word(bytes, at + 4)? == kind).then_some(data)
    };
    let Some(text) = chunk(12, 0x4e4f_534a) else {
        return damaged("the file ends early");
    };
    let next = 20 + text.len().next_multiple_of(4);
    Ok((text, chunk(next, 0x004e_4942)))
}

/// How much memory the parts of a text take at most, or a little more. An empty list takes 32 bytes, but has only two.
pub(super) fn weight(text: &str) -> usize {
    let (mut sum, mut quoted, mut escaped) = (0_usize, false, false);
    for b in text.bytes() {
        if quoted {
            (quoted, escaped) = (escaped || b != b'"', !escaped && b == b'\\');
            continue;
        }
        sum = sum.saturating_add(match b {
            // However short it is, less isn't given out.
            b'"' => {
                quoted = true;
                32
            }
            // Lists have room for four items from the beginning, and twice as much as they need later.
            b'{' => 4 * size_of::<(String, Json)>(),
            b'[' => 4 * size_of::<Json>(),
            b',' => 2 * size_of::<Json>(),
            // Where there are names, this comes on top of the commas.
            b':' => 2 * size_of::<String>(),
            _ => 0,
        });
    }
    sum.saturating_add(text.len())
}

/// Refuses objects with so many names that looking for one takes long. What nobody looks at can have any number.
pub(super) fn check(json: &Json, known: &[&str]) -> Result<()> {
    let mut open = vec![(json, false)];
    while let Some((j, extensions)) = open.pop() {
        match j {
            Json::Obj(fields) if fields.len() > NAMES => {
                return damaged("an object has too many names");
            }
            Json::Obj(fields) => {
                let looked_at = fields.iter().filter(|(name, _)| {
                    name != "extras" && (!extensions || known.contains(&name.as_str()))
                });
                open.extend(looked_at.map(|(name, j)| (j, name == "extensions")));
            }
            Json::Arr(items) => {
                let inner = items
                    .iter()
                    .filter(|j| matches!(j, Json::Obj(_) | Json::Arr(_)));
                open.extend(inner.map(|j| (j, false)));
            }
            _ => {}
        }
    }
    Ok(())
}

/// The value of a digit in base 64.
fn digit(b: u8) -> Option<u32> {
    let v = match b {
        b'A'..=b'Z' => b - b'A',
        b'a'..=b'z' => b - b'a' + 26,
        b'0'..=b'9' => b - b'0' + 52,
        b'+' | b'-' => 62,
        b'/' | b'_' => 63,
        _ => return None,
    };
    Some(u32::from(v))
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 2);
    for part in text.chunks(4) {
        let mut bits = 0;
        for i in 0..4 {
            let value = part.get(i).map_or(Some(0), |&b| digit(b))?;
            bits = bits << 6 | value;
        }
        let [_, bytes @ ..] = bits.to_be_bytes();
        // One digit alone isn't enough for a byte.
        let whole = part.len().checked_sub(1).filter(|&n| n > 0)?;
        out.extend_from_slice(&bytes[..whole]);
    }
    Some(out)
}

/// A name in which some signs are written as `%` and two digits.
fn unescape(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        let digits = name.get(i + 1..i + 3).filter(|_| b == b'%');
        // A sign before a digit would count as a part of the number.
        let digits = digits.filter(|d| d.bytes().all(|d| d.is_ascii_hexdigit()));
        let escaped = digits.and_then(|d| u8::from_str_radix(d, 16).ok());
        out.push(escaped.unwrap_or(b));
        i += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Gets what an address stands for: bytes in the address itself, or another file.
pub(super) fn fetch(uri: &str, file: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Result<Vec<u8>> {
    if let Some(data) = uri.strip_prefix("data:") {
        let bytes = data.split_once(";base64,").and_then(|(_, t)| base64(t));
        return bytes.ok_or(Error::Damaged("data in the file has a wrong form"));
    }
    let name = unescape(uri);
    file(&name).ok_or(Error::Missing(name))
}

/// What says that a part of a buffer is packed, or that a buffer is only there for those who can't unpack.
fn packing(j: &Json) -> Option<&Json> {
    extension(j, "KHR_meshopt_compression").or_else(|| extension(j, "EXT_meshopt_compression"))
}

/// The numbers of a file.
pub(super) struct Data<'a> {
    pub json: &'a Json,
    pub buffers: Vec<Cow<'a, [u8]>>,
    /// The parts of buffers that were packed, by their places among all parts.
    unpacked: Vec<Option<Vec<u8>>>,
    /// How many bytes may still be used.
    pub left: usize,
    /// How many may still be given back.
    pub passing: u64,
}

/// Where numbers are.
struct List<'d> {
    /// The bytes, and how far apart two items are. Without them, all numbers are 0.
    bytes: Option<(&'d [u8], usize)>,
    /// How many items there are, and how many numbers each has.
    count: usize,
    width: usize,
    kind: Kind,
    /// Whether whole numbers stand for parts of 1.
    parts: bool,
}

/// What a number looks like.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    I8,
    U8,
    I16,
    U16,
    U32,
    F32,
}

impl Kind {
    fn new(code: usize) -> Result<Self> {
        Ok(match code {
            5120 => Self::I8,
            5121 => Self::U8,
            5122 => Self::I16,
            5123 => Self::U16,
            5125 => Self::U32,
            5126 => Self::F32,
            _ => return damaged("numbers of an unknown kind"),
        })
    }

    const fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::U32 | Self::F32 => 4,
        }
    }

    /// Reads one. `b` has at least as many bytes as it needs.
    fn read(self, b: &[u8], parts: bool) -> f32 {
        let part = |v: f32, whole: f32| if parts { (v / whole).max(-1.0) } else { v };
        match self {
            Self::I8 => part(f32::from(b[0] as i8), 127.0),
            Self::U8 => part(f32::from(b[0]), 255.0),
            Self::I16 => part(f32::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
            Self::U16 => part(f32::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
            Self::U32 => part(self.read_whole(b) as f32, u32::MAX as f32),
            Self::F32 => f32::from_bits(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        }
    }

    fn read_whole(self, b: &[u8]) -> u32 {
        match self {
            Self::U8 => b[0].into(),
            Self::U16 => u16::from_le_bytes([b[0], b[1]]).into(),
            Self::U32 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            _ => 0,
        }
    }
}

impl<'a> Data<'a> {
    /// All parts of a file, with the other files that it needs.
    pub fn new(
        json: &'a Json,
        own: Option<&'a [u8]>,
        file: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        used: usize,
        most: usize,
    ) -> Result<Self> {
        let mut data = Self {
            json,
            buffers: Vec::new(),
            unpacked: Vec::new(),
            left: most,
            passing: PASSING,
        };
        data.spend(used, 1)?;
        for (i, buffer) in list(json, "buffers").iter().enumerate() {
            let is_needed = !packing(buffer).is_some_and(|j| flag(j, "fallback"));
            let uri = buffer.get("uri").and_then(Json::as_str);
            let bytes = match (uri.filter(|_| is_needed), own) {
                (Some(uri), _) => Cow::Owned(fetch(uri, file)?),
                (None, Some(own)) if i == 0 && is_needed => Cow::Borrowed(own),
                // Extensions put something else in the place of this one.
                _ => Cow::Borrowed(&[][..]),
            };
            data.spend(bytes.len(), 1)?;
            data.buffers.push(bytes);
        }
        for view in list(json, "bufferViews") {
            let unpacked = packing(view).map(|j| data.unpack(j)).transpose()?;
            data.unpacked.push(unpacked);
        }
        Ok(data)
    }

    /// Unpacks a part of a buffer.
    fn unpack(&mut self, j: &Json) -> Result<Vec<u8>> {
        let mode = match text(j, "mode") {
            "ATTRIBUTES" => Mode::Attributes,
            "TRIANGLES" => Mode::Triangles,
            "INDICES" => Mode::Indices,
            _ => return damaged("numbers that are packed in an unknown way"),
        };
        let filter = match text(j, "filter") {
            "" | "NONE" => Filter::None,
            "OCTAHEDRAL" => Filter::Octahedral,
            "QUATERNION" => Filter::Quaternion,
            "EXPONENTIAL" => Filter::Exponential,
            "COLOR" => Filter::Color,
            _ => return damaged("numbers that are packed in an unknown way"),
        };
        let (count, stride) = (whole_or(j, "count", 0)?, whole_or(j, "byteStride", 0)?);
        self.spend(count, stride)?;
        let unpacked = unpack(self.part(j)?, count, stride, mode, filter);
        unpacked.ok_or(Error::Damaged("packed numbers are damaged"))
    }

    /// The bytes that something says that it has.
    fn part(&self, j: &Json) -> Result<&[u8]> {
        let buffer = whole_or(j, "buffer", usize::MAX)?;
        let from = whole_or(j, "byteOffset", 0)?;
        let length = whole_or(j, "byteLength", 0)?;
        let bytes = self.buffers.get(buffer);
        let bytes = bytes.and_then(|b| b.get(from..from.checked_add(length)?));
        bytes.ok_or(Error::Damaged("a buffer ends early"))
    }

    /// Counts what is about to be kept.
    pub fn spend(&mut self, count: usize, bytes: usize) -> Result<()> {
        let needed = count.checked_mul(bytes);
        match needed.and_then(|n| self.left.checked_sub(n)) {
            Some(left) => {
                self.left = left;
                Ok(())
            }
            None => Err(Error::TooLarge("a model")),
        }
    }

    /// Counts that everything is gone again that was counted since so many bytes were left.
    pub fn give_back(&mut self, left: usize) -> Result<()> {
        self.pass(left - self.left)?;
        self.left = left;
        Ok(())
    }

    /// Counts bytes that are needed only for a while.
    pub fn pass(&mut self, bytes: usize) -> Result<()> {
        let rest = self.passing.checked_sub(bytes as u64);
        self.passing = rest.ok_or(Error::TooLarge("a model"))?;
        Ok(())
    }

    /// A part of a buffer, and the distance between items if it has one.
    pub fn view(&self, index: usize) -> Result<(&[u8], usize)> {
        let Some(view) = list(self.json, "bufferViews").get(index) else {
            return damaged("a part of a buffer isn't there");
        };
        let bytes = match self.unpacked.get(index) {
            Some(Some(bytes)) => bytes,
            _ => self.part(view)?,
        };
        Ok((bytes, whole_or(view, "byteStride", 0)?))
    }

    /// Bytes for items of a size, from a place in a part of a buffer.
    fn items(&self, j: &Json, size: usize, count: usize) -> Result<Option<(&[u8], usize)>> {
        let Some(view) = whole(j, "bufferView")? else {
            return Ok(None);
        };
        let (bytes, stride) = self.view(view)?;
        let stride = if stride == 0 { size } else { stride };
        let needed = (count - 1)
            .checked_mul(stride)
            .and_then(|n| n.checked_add(size));
        let bytes = bytes.get(whole_or(j, "byteOffset", 0)?..);
        match (bytes, needed) {
            (Some(bytes), Some(needed)) if needed <= bytes.len() => Ok(Some((bytes, stride))),
            _ => damaged("a list ends early"),
        }
    }

    fn list(&self, j: &Json) -> Result<List<'_>> {
        let kind = Kind::new(whole_or(j, "componentType", 0)?)?;
        let width = match text(j, "type") {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            "MAT4" => 16,
            _ => return damaged("a list with items of an unknown kind"),
        };
        let count = whole_or(j, "count", 0)?;
        if count == 0 {
            return damaged("a list without items");
        }
        Ok(List {
            bytes: self.items(j, kind.size() * width, count)?,
            count,
            width,
            kind,
            parts: flag(j, "normalized"),
        })
    }

    /// Reads a list with some of its items replaced, if it says so.
    fn read<T: Copy + Default, const N: usize>(
        &mut self,
        index: usize,
        read: impl Fn(Kind, &[u8], bool) -> T,
    ) -> Result<Vec<[T; N]>> {
        let json = self.json;
        let Some(j) = list(json, "accessors").get(index) else {
            return damaged("a list isn't there");
        };
        let count = whole_or(j, "count", 0)?;
        self.spend(count, size_of::<[T; N]>())?;
        let own = self.list(j)?;
        if own.width != N {
            return damaged("a list has items of the wrong kind");
        }
        let item = |list: &List, i: usize| {
            let mut item = [T::default(); N];
            if let Some((bytes, stride)) = list.bytes {
                let size = list.kind.size();
                let bytes = bytes[i * stride..].chunks_exact(size);
                for (out, b) in item.iter_mut().zip(bytes) {
                    *out = read(list.kind, b, list.parts);
                }
            }
            item
        };
        let mut out: Vec<[T; N]> = (0..count).map(|i| item(&own, i)).collect();
        if let Some(sparse) = j.get("sparse") {
            let count = whole_or(sparse, "count", 0)?;
            if count == 0 || count > own.count {
                return damaged("a list replaces too many items");
            }
            let places = object(sparse, "indices");
            let kind = Kind::new(whole_or(places, "componentType", 0)?)?;
            let places = self.items(places, kind.size(), count)?;
            let values = List {
                bytes: self.items(object(sparse, "values"), own.kind.size() * N, count)?,
                ..own
            };
            let Some((places, stride)) = places else {
                return damaged("a list doesn't say what it replaces");
            };
            for i in 0..count {
                let place = kind.read_whole(&places[i * stride..]) as usize;
                match out.get_mut(place) {
                    Some(out) => *out = item(&values, i),
                    None => return damaged("a list replaces an item that isn't there"),
                }
            }
        }
        Ok(out)
    }

    /// A list of so many numbers each.
    pub fn numbers<const N: usize>(&mut self, index: usize) -> Result<Vec<[f32; N]>> {
        self.read(index, Kind::read)
    }

    /// A list of so many whole numbers each.
    pub fn whole<const N: usize>(&mut self, index: usize) -> Result<Vec<[u32; N]>> {
        self.read(index, |kind, b, _| kind.read_whole(b))
    }

    /// How many numbers each item of a list has.
    pub fn width(&self, index: usize) -> usize {
        match list(self.json, "accessors").get(index) {
            Some(j) if text(j, "type") == "VEC3" => 3,
            Some(j) if text(j, "type") == "VEC4" => 4,
            _ => 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_base_64() {
        assert_eq!(base64("SGVsbG8=").unwrap(), b"Hello");
        assert_eq!(base64("SGVsbG8h").unwrap(), b"Hello!");
        assert_eq!(base64("SGVsbA").unwrap(), b"Hell");
        assert_eq!(base64("").unwrap(), b"");
        assert!(base64("SGVsb").is_none() && base64("SG!s").is_none());
        assert_eq!(unescape("a%20b%C3%A9%"), "a bé%");
        assert_eq!(unescape("%zz%é"), "%zz%é");
        assert_eq!(unescape("a%+5b"), "a%+5b");
    }

    /// The parts of a text take no more memory than was counted before they were made.
    #[test]
    fn a_text_is_counted() {
        // Nothing that is given out takes less than 32 bytes.
        fn text(s: &String) -> usize {
            (s.capacity() + 8).max(32)
        }
        fn takes(j: &Json) -> usize {
            match j {
                Json::Str(s) => text(s),
                Json::Arr(items) => {
                    items.capacity() * size_of::<Json>() + items.iter().map(takes).sum::<usize>()
                }
                Json::Obj(fields) => {
                    let inner = fields.iter().map(|(name, j)| text(name) + takes(j));
                    fields.capacity() * size_of::<(String, Json)>() + inner.sum::<usize>()
                }
                _ => 0,
            }
        }
        for one in [
            "1",
            "\"a\"",
            "[]",
            "{}",
            "[1]",
            r#"{"a":1}"#,
            r#"{"a":"b"}"#,
        ] {
            for count in [1, 5, 9, 129] {
                let items = vec![one; count].join(",");
                let names: Vec<_> = (0..count).map(|i| format!("\"{i}\":{one}")).collect();
                for whole in [format!("[{items}]"), format!("{{{}}}", names.join(","))] {
                    let (is, counted) = (takes(&Json::parse(&whole).unwrap()), weight(&whole));
                    assert!(is <= counted, "{count} times {one}: {is}, not {counted}");
                }
            }
        }
    }
}
