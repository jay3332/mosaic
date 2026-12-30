//! Pictures of the program: numbers for the scene, and decoding when one is shown for the first time.
//!
//! Only `mos_image_url` and `mos_image_bytes` know the decoder, so that a program without files of pictures doesn't contain it. A picture
//! from numbers is there at once: a program can show another one in every frame, with no moment without a picture in between.

#[cfg(any(feature = "picture", feature = "camera"))]
use std::collections::VecDeque;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::rc::Rc;
use std::sync::Arc;

use mosaic_paint::{Image as Pixels, Numbers, Pixmap};
use mosaic_scene::{ImageRef, Picture, Value};

use crate::abi::{Image, List, TextRef};
use crate::core::{borrow, is_static, mos_alloc, mos_free};
use crate::nodes::Number;
use crate::ops::{Arrival, arrive, work};
use crate::runtime::{Runtime, with};

/// Where the data of a picture is.
#[derive(Clone)]
enum Source {
    /// A path, or an address in the network.
    Address(String),
    /// Data that is a part of the program.
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
}

/// What another thread has made of a picture.
pub(crate) enum Made {
    /// Its pixels, and its file if that is a drawing.
    Picture(Pixmap, Option<Arc<[u8]>>),
    /// More pixels of a drawing, if they could be made.
    Larger(Option<Pixmap>),
    /// The file of a model in space.
    #[cfg(feature = "space")]
    Model(Arc<[u8]>),
    /// It can't be shown.
    Nothing,
}

enum State {
    /// Nobody has shown it yet.
    New(Source),
    Coming,
    There(Picture),
    /// It moves.
    #[cfg(any(feature = "picture", feature = "camera"))]
    Live(Live),
    /// It can't be shown.
    Broken,
}

/// Where pictures that move come from: a player or the camera, whose number both functions get.
#[cfg(any(feature = "picture", feature = "camera"))]
pub(crate) struct Film {
    /// Hears whether somebody sees it. Only then there are new ones, and [`frame_is_there`] is called for each.
    pub see: fn(i32, bool),
    /// Gives the newest one, and takes the memory of an older one.
    pub next: fn(i32, Option<Vec<u32>>) -> Option<mosaic_media::Picture>,
    /// Whether another one is about to come, by the time of a test. It hears whether there was one at all.
    #[cfg(feature = "headless")]
    pub is_late: fn(i32, bool) -> bool,
}

/// A picture that moves.
#[cfg(any(feature = "picture", feature = "camera"))]
struct Live {
    film: &'static Film,
    is_seen: bool,
    /// The last two: once there is another one, the memory of the older one can be used again.
    shown: VecDeque<Picture>,
}

/// The same picture has the same number.
#[derive(Clone, PartialEq, Eq, Hash)]
enum Name {
    Address(String),
    /// Where data in the program is, and its length: found without looking at the data.
    Static(Kind, usize, usize),
    /// Two hashes of data with keys that nobody knows, and its length.
    Content(Kind, u64, u64, usize),
    /// What this player shows, or for 0 the camera.
    #[cfg(any(feature = "picture", feature = "camera"))]
    Live(i32),
}

/// What data means.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    File,
    /// Colors in rows of this many pixels.
    Pixels(i32),
    /// Numbers of type `float` in rows of this many.
    Values(i32),
}

struct Entry {
    /// How many `mos_image` have this number, and how many slots and drawings of nodes.
    owners: u32,
    /// Whether it is among those that may be forgotten.
    is_loose: bool,
    names: Vec<Name>,
    state: State,
    /// More pixels of it are being made.
    is_growing: bool,
}

/// Takes the number of a drawing, its file, and how many pixels it needs.
type Enlarge = fn(u32, Arc<[u8]>, (u32, u32));

/// All pictures.
#[derive(Default)]
pub(crate) struct Images {
    /// By number, from 1.
    all: HashMap<u32, Entry>,
    names: HashMap<Name, u32>,
    last: u32,
    /// Those that lost their last owner. A view that is leaving can still show them.
    loose: Vec<u32>,
    /// How many slots and drawings of nodes have pictures.
    held: usize,
    keys: [RandomState; 2],
    /// Decodes on another thread. Set with the first picture.
    load: Option<fn(u32, Source)>,
    /// The same for more pixels of a drawing.
    enlarge: Option<Enlarge>,
}

impl Images {
    /// There are pictures from files. Nothing else may name the decoder.
    fn read_files(&mut self) {
        self.load = Some(load);
        self.enlarge = Some(enlarge);
    }

    /// Another owner for the picture with this name, if there is one.
    fn find(&mut self, name: &Name) -> Option<u32> {
        let number = *self.names.get(name)?;
        self.all.get_mut(&number)?.owners += 1;
        Some(number)
    }

    fn add(&mut self, name: Name, state: impl FnOnce() -> State) -> u32 {
        if let Some(number) = self.find(&name) {
            return number;
        }
        loop {
            self.last = self.last.wrapping_add(1).max(1);
            if !self.all.contains_key(&self.last) {
                break;
            }
        }
        self.names.insert(name.clone(), self.last);
        let entry = Entry {
            owners: 1,
            is_loose: false,
            names: vec![name],
            state: state(),
            is_growing: false,
        };
        self.all.insert(self.last, entry);
        self.last
    }

    fn add_bytes(&mut self, kind: Kind, bytes: &[u8]) -> u32 {
        let name = self.name_of(kind, bytes);
        self.add(name, || match kind {
            Kind::File => State::New(Source::Bytes(bytes.into())),
            Kind::Pixels(width) => from_pixels(width, bytes),
            Kind::Values(width) => from_values(width, bytes),
        })
    }

    fn add_static(&mut self, kind: Kind, bytes: &'static [u8]) -> u32 {
        let place = Name::Static(kind, bytes.as_ptr() as usize, bytes.len());
        if let Some(number) = self.find(&place) {
            return number;
        }
        let name = self.name_of(kind, bytes);
        let number = self.add(name, || match kind {
            Kind::File => State::New(Source::Static(bytes)),
            Kind::Pixels(width) => from_pixels(width, bytes),
            Kind::Values(width) => from_values(width, bytes),
        });
        if let Some(entry) = self.all.get_mut(&number) {
            entry.names.push(place.clone());
        }
        self.names.insert(place, number);
        number
    }

    fn name_of(&self, kind: Kind, bytes: &[u8]) -> Name {
        let [one, two] = self.keys.each_ref().map(|key| {
            let mut hasher = key.build_hasher();
            hasher.write(bytes);
            hasher.finish()
        });
        Name::Content(kind, one, two, bytes.len())
    }

    fn keep(&mut self, number: u32) {
        if let Some(entry) = self.all.get_mut(&number) {
            entry.owners += 1;
        }
    }

    /// Forgets an owner. Without any, the picture stays until [`forget`](Self::forget).
    fn drop(&mut self, number: u32) {
        let Some(entry) = self.all.get_mut(&number) else {
            return;
        };
        entry.owners -= 1;
        if entry.owners == 0 && !std::mem::replace(&mut entry.is_loose, true) {
            self.loose.push(number);
        }
    }

    /// Forgets the pictures that have no owner and that nobody shows, and gives their numbers.
    fn forget(&mut self, shown: &HashSet<u32>) -> Vec<u32> {
        let mut gone = Vec::new();
        for number in std::mem::take(&mut self.loose) {
            let Some(entry) = self.all.get_mut(&number) else {
                continue;
            };
            if entry.owners > 0 {
                entry.is_loose = false;
            } else if shown.contains(&number) || matches!(entry.state, State::Coming) {
                // One that comes late is still better than one that is even older.
                self.loose.push(number);
            } else if let Some(entry) = self.all.remove(&number) {
                for name in entry.names {
                    self.names.remove(&name);
                }
                gone.push(number);
            }
        }
        gone
    }

    /// A scene shows it.
    pub fn want(&mut self, image: ImageRef) {
        let (Some(entry), Some(load)) = (self.all.get_mut(&image.0), self.load) else {
            return;
        };
        if let State::New(source) = &entry.state {
            let source = source.clone();
            entry.state = State::Coming;
            load(image.0, source);
        }
    }

    /// A scene shows a drawing larger than it is, and needs so many pixels.
    pub fn want_larger(&mut self, image: ImageRef, size: (u32, u32)) {
        let (Some(entry), Some(enlarge)) = (self.all.get_mut(&image.0), self.enlarge) else {
            return;
        };
        if let State::There(Picture {
            drawing: Some(file),
            ..
        }) = &entry.state
        {
            entry.is_growing = true;
            enlarge(image.0, file.clone(), size);
        }
    }

    /// The file of a picture, if it is here and nothing has to be waited for.
    #[cfg(feature = "sound")]
    pub fn file_of(&self, image: ImageRef) -> Option<Vec<u8>> {
        let entry = self.all.get(&image.0)?;
        let of_name = entry.names.iter().find_map(|name| match name {
            Name::Address(address) if !address.contains(':') => {
                crate::services::files::read_asset(address).ok()
            }
            // SAFETY: the data is part of the program, and was there with this length.
            Name::Static(Kind::File, place, length) => {
                Some(unsafe { std::slice::from_raw_parts(*place as *const u8, *length).to_vec() })
            }
            _ => None,
        });
        of_name.or_else(|| match &entry.state {
            State::New(Source::Bytes(data)) => Some(data.to_vec()),
            _ => None,
        })
    }

    /// Whether it is known that it can't be shown.
    pub fn is_broken(&self, image: ImageRef) -> bool {
        let entry = self.all.get(&image.0);
        entry.is_none_or(|entry| matches!(entry.state, State::Broken))
    }

    /// What it looks like, if it is there.
    pub fn picture(&self, image: ImageRef) -> Option<Picture> {
        match &self.all.get(&image.0)?.state {
            State::There(picture) => Some(picture.clone()),
            #[cfg(any(feature = "picture", feature = "camera"))]
            State::Live(live) => live.shown.back().cloned(),
            _ => None,
        }
    }

    /// Notes that a scene shows a picture that moves. If nobody did before, whoever makes it has to hear that.
    #[cfg(any(feature = "picture", feature = "camera"))]
    pub fn see(&mut self, image: ImageRef) -> Option<(&'static Film, i32)> {
        let entry = self.all.get_mut(&image.0)?;
        let State::Live(live) = &mut entry.state else {
            return None;
        };
        let line = match entry.names[..] {
            [Name::Live(line)] if !live.is_seen => line,
            _ => return None,
        };
        live.is_seen = true;
        Some((live.film, line))
    }

    #[cfg(feature = "test-host")]
    pub fn count(&self) -> usize {
        self.all.len()
    }

    /// Whether a picture is still being decoded.
    #[cfg(feature = "headless")]
    pub fn are_coming(&self) -> bool {
        let mut all = self.all.values();
        all.any(|entry| {
            #[cfg(any(feature = "picture", feature = "camera"))]
            if let State::Live(live) = &entry.state {
                let [Name::Live(line)] = entry.names[..] else {
                    return false;
                };
                return live.is_seen && (live.film.is_late)(line, !live.shown.is_empty());
            }
            entry.is_growing || matches!(entry.state, State::Coming)
        })
    }
}

/// The pictures in a value.
pub(crate) fn pictures_of(value: &Value) -> Vec<u32> {
    let mut all = Vec::new();
    value.each_image(&mut |image| all.push(image.0));
    all.retain(|number| *number != 0);
    all
}

impl Runtime {
    /// A slot of a node, or its drawing, shows these pictures from now on, and no others.
    pub fn hold(&mut self, node: Number, slot: u32, pictures: Vec<u32>) {
        if pictures.is_empty() && self.images.held == 0 {
            return;
        }
        let Some(entry) = self.nodes.get_mut(node) else {
            return;
        };
        pictures.iter().for_each(|number| self.images.keep(*number));
        let mut before = Vec::new();
        if let Some(more) = &mut entry.more
            && let Some(at) = more.pictures.iter().position(|(other, _)| *other == slot)
        {
            before.push(more.pictures.swap_remove(at));
        }
        if !pictures.is_empty() {
            self.images.held += 1;
            let more = entry.more.get_or_insert_default();
            more.pictures.push((slot, pictures));
        }
        self.let_go(before);
    }

    /// What nodes had isn't theirs any more.
    pub fn let_go(&mut self, held: Vec<(u32, Vec<u32>)>) {
        self.images.held -= held.len();
        let numbers = held.into_iter().flat_map(|(_, pictures)| pictures);
        numbers.for_each(|number| self.images.drop(number));
    }

    /// Forgets the pictures that nobody has or shows.
    pub fn forget_pictures(&mut self) {
        if self.images.loose.is_empty() {
            return;
        }
        let mut shown = HashSet::new();
        for window in self.windows.iter_mut().filter(|window| !window.is_free()) {
            // What a scene at work shows can't be known.
            let Some(scene) = window.scene() else { return };
            scene.each_image(&mut |image| {
                shown.insert(image.0);
            });
        }
        for number in self.images.forget(&shown) {
            for scene in self.windows.iter_mut().filter_map(|window| window.scene()) {
                scene.set_image(ImageRef(number), None);
            }
        }
    }
}

/// A picture from the colors of its pixels, which are not premultiplied.
fn from_pixels(width: i32, bytes: &[u8]) -> State {
    let pixels = u32::try_from(width).ok().filter(|width| *width > 0);
    let pixels = pixels.and_then(|width| {
        let height = u32::try_from(bytes.len() / 4 / width as usize).ok()?;
        Pixmap::from_straight(width, height, bytes).filter(|_| height > 0)
    });
    if let Some(pixels) = pixels {
        return State::There(Picture::new(mosaic_paint::Image::new(pixels)));
    }
    let count = bytes.len();
    crate::stop::warn(
        "image.broken",
        &format!("{count} bytes aren't whole rows of {width} pixels with 4 bytes each"),
    );
    State::Broken
}

/// A picture from numbers, each of which is a `float` as it is in memory.
fn from_values(width: i32, bytes: &[u8]) -> State {
    let (values, _) = bytes.as_chunks();
    let values: Vec<_> = values.iter().map(|v| f32::from_ne_bytes(*v)).collect();
    let count = values.len();
    let numbers = u32::try_from(width).ok();
    if let Some(numbers) = numbers.and_then(|width| Numbers::new(width, values)) {
        return State::There(Picture::of_numbers(numbers));
    }
    crate::stop::warn(
        "image.broken",
        &format!("{count} numbers aren't whole rows of {width}"),
    );
    State::Broken
}

/// Another thread has decoded a picture, or couldn't.
pub(crate) fn came(number: u32, made: Made) {
    with(|rt| {
        // It may have been forgotten.
        let Some(entry) = rt.images.all.get_mut(&number) else {
            return;
        };
        let picture = match (made, &mut entry.state) {
            (Made::Picture(pixels, drawing), state) => {
                let picture = Picture {
                    drawing,
                    ..Picture::new(Pixels::new(pixels))
                };
                *state = State::There(picture.clone());
                Some(picture)
            }
            #[cfg(feature = "space")]
            (Made::Model(file), state) => {
                let picture = Picture::of_model(file);
                *state = State::There(picture.clone());
                Some(picture)
            }
            (Made::Larger(pixels), State::There(picture)) => {
                entry.is_growing = false;
                let Some(pixels) = pixels else { return };
                // Each window asks for itself.
                let has = picture.larger.as_ref().map_or(0, |has| has.width());
                if pixels.width() > has {
                    picture.larger = Some(Rc::new(Pixels::new(pixels)));
                }
                Some(picture.clone())
            }
            (_, state) => {
                *state = State::Broken;
                None
            }
        };
        for scene in rt.windows.iter_mut().filter_map(|window| window.scene()) {
            match &picture {
                Some(picture) => {
                    scene.set_image(ImageRef(number), Some(picture.clone()));
                }
                None => scene.no_image(ImageRef(number)),
            }
        }
    });
}

/// A new picture of this player or camera can be fetched. This can be called on any thread.
#[cfg(any(feature = "picture", feature = "camera"))]
pub(crate) fn frame_is_there(line: i32, film: &'static Film) {
    arrive(Arrival::Frame(line, film));
    #[cfg(feature = "terminal")]
    if IS_SLOW.load(std::sync::atomic::Ordering::Relaxed) {
        // The thread that makes them leaves out those that are late by then.
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Whether ten pictures in a second are enough, as in a terminal, which gets each as text.
#[cfg(all(feature = "terminal", any(feature = "picture", feature = "camera")))]
pub(crate) static IS_SLOW: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// A picture that stays the same for the program while what it shows changes. The camera has the number 0.
#[cfg(any(feature = "picture", feature = "camera"))]
pub(crate) fn live(line: i32, film: &'static Film) -> *mut Image {
    give(with(|rt| {
        let new = || {
            State::Live(Live {
                film,
                is_seen: false,
                shown: VecDeque::new(),
            })
        };
        rt.images.add(Name::Live(line), new)
    }))
}

/// Fetches the newest picture of a player or camera, and gives it to all windows.
#[cfg(any(feature = "picture", feature = "camera"))]
pub(crate) fn next_frame(line: i32, film: &Film) {
    let found = with(|rt| {
        let number = *rt.images.names.get(&Name::Live(line))?;
        let entry = rt.images.all.get_mut(&number)?;
        let State::Live(live) = &mut entry.state else {
            return None;
        };
        let old = (live.shown.len() > 1).then(|| live.shown.pop_front());
        Some((number, old.flatten()))
    });
    // The program may have forgotten it, and nobody shows it.
    let Some((number, old)) = found else {
        return (film.see)(line, false);
    };
    let Some(next) = (film.next)(line, old.and_then(Picture::into_pixels)) else {
        return;
    };
    let size = (next.width, next.height);
    let Some(next) = Picture::live(line.unsigned_abs().into(), size, next.pixels) else {
        return;
    };
    let is_shown = with(|rt| {
        let mut is_shown = false;
        for window in rt.windows.iter_mut().filter(|window| !window.is_free()) {
            // One that is at work may show it.
            is_shown |= (window.scene())
                .is_none_or(|scene| scene.set_image(ImageRef(number), Some(next.clone())));
        }
        let Some(entry) = rt.images.all.get_mut(&number) else {
            return is_shown;
        };
        let State::Live(live) = &mut entry.state else {
            return is_shown;
        };
        live.is_seen = is_shown;
        if is_shown {
            live.shown.push_back(next);
            return true;
        }
        // Whoever shows it again asks for it again.
        live.shown.clear();
        for scene in rt.windows.iter_mut().filter_map(|window| window.scene()) {
            scene.set_image(ImageRef(number), None);
        }
        false
    });
    if !is_shown {
        (film.see)(line, false);
    }
}

fn load(number: u32, source: Source) {
    #[cfg(target_family = "wasm")]
    if let Source::Address(address) = &source
        && !address.starts_with("data:")
    {
        // The page has it.
        return crate::front::web::load_picture(number, address);
    }
    work("pictures", move || {
        let made = match &source {
            Source::Static(bytes) => decode(bytes, "a picture of the program"),
            Source::Bytes(bytes) => decode(bytes, "a picture"),
            Source::Address(address) => match fetch(address) {
                Ok(bytes) => decode(&bytes, address),
                Err(why) => {
                    crate::stop::warn("image.missing", &format!("{address}: {why}"));
                    Made::Nothing
                }
            },
        };
        arrive(Arrival::Picture(number, made));
    });
}

fn enlarge(number: u32, file: Arc<[u8]>, size: (u32, u32)) {
    work("pictures", move || {
        let made = Made::Larger(pixels(&file, "a drawing", Some(size)));
        arrive(Arrival::Picture(number, made));
    });
}

fn decode(bytes: &[u8], name: &str) -> Made {
    #[cfg(feature = "space")]
    if bytes.starts_with(b"glTF") {
        return Made::Model(bytes.into());
    }
    let Some(pixels) = pixels(bytes, name, None) else {
        return Made::Nothing;
    };
    let is_drawing = mosaic_image::Format::detect(bytes) == Some(mosaic_image::Format::Svg);
    Made::Picture(pixels, is_drawing.then(|| bytes.into()))
}

/// The pixels of a file. A drawing has so many as `target` says.
fn pixels(bytes: &[u8], name: &str, target: Option<(u32, u32)>) -> Option<Pixmap> {
    let options = mosaic_image::Options {
        target,
        ..Default::default()
    };
    let pixels = mosaic_image::decode(bytes, options)
        .inspect_err(|why| crate::stop::warn("image.broken", &format!("{name}: {why}")))
        .ok()?;
    let colors = pixels.data.as_chunks::<4>().0.iter();
    let colors = colors.map(|c| u32::from_le_bytes(*c));
    Pixmap::from_pixels(pixels.width, pixels.height, colors.collect())
}

/// The page has loaded a picture, or couldn't.
#[cfg(target_family = "wasm")]
pub(crate) fn loaded(number: u32, bytes: Option<Vec<u8>>) {
    let made = bytes.map_or(Made::Nothing, |bytes| decode(&bytes, "a picture"));
    arrive(Arrival::Picture(number, made));
}

/// Reads a picture from where its address says.
fn fetch(address: &str) -> Result<Vec<u8>, String> {
    #[cfg(not(target_family = "wasm"))]
    if address.starts_with("https://") || address.starts_with("http://") {
        return crate::services::http::fetch(address);
    }
    if let Some(data) = address.strip_prefix("data:") {
        let (kind, data) = data.split_once(',').ok_or("this isn't data")?;
        return Ok(if kind.ends_with(";base64") {
            from_base64(data).ok_or("this isn't base64")?
        } else {
            percent_decoded(data)
        });
    }
    crate::services::files::read_asset(address)
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    Some(out)
}

fn percent_decoded(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = |at: usize| (*bytes.get(at)? as char).to_digit(16);
        if bytes[at] == b'%'
            && let (Some(high), Some(low)) = (hex(at + 1), hex(at + 2))
        {
            out.push((high * 16 + low) as u8);
            at += 3;
        } else {
            out.push(bytes[at]);
            at += 1;
        }
    }
    out
}

/// A picture that comes when a test says so.
#[cfg(feature = "test-host")]
pub(crate) fn coming(name: String) -> *mut Image {
    give(with(|rt| {
        rt.images.add(Name::Address(name), || State::Coming)
    }))
}

fn give(number: u32) -> *mut Image {
    // SAFETY: a new block that is large enough is written.
    unsafe {
        let image = mos_alloc(size_of::<Image>()).cast::<Image>();
        image.write(Image { owners: 1, number });
        image
    }
}

/// A picture at an address: a path from the folder of the program, `https:`, or `data:`.
///
/// # Safety
/// `address` is a string of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_image_url(address: TextRef) -> *mut Image {
    // SAFETY: the caller promises it.
    let address = unsafe { borrow(address) };
    give(with(|rt| {
        rt.images.read_files();
        let name = Name::Address(address.to_owned());
        rt.images
            .add(name, || State::New(Source::Address(address.to_owned())))
    }))
}

/// A picture in a format that is known.
///
/// # Safety
/// `data` is a list of bytes of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_image_bytes(data: *const List<u8>) -> *mut Image {
    with(|rt| rt.images.read_files());
    // SAFETY: the caller promises it.
    unsafe { of_data(Kind::File, data) }
}

/// A picture from the red, green, blue and alpha of its pixels, not premultiplied, in rows of `width` pixels.
///
/// # Safety
/// `data` is a list of bytes of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_image_pixels(data: *const List<u8>, width: i32) -> *mut Image {
    // SAFETY: the caller promises it.
    unsafe { of_data(Kind::Pixels(width), data) }
}

/// A gray picture of a size, or one clear pixel for 0: `still_picture` in `std/core/media.mos`.
#[unsafe(no_mangle)]
pub extern "C" fn mos_image_still(width: f64, height: f64) -> *mut Image {
    let [width, height] = [width, height].map(|side| side.clamp(0.0, 4096.0) as usize);
    let (width, colors) = if width * height > 0 {
        (width, [128, 128, 128, 255].repeat(width * height))
    } else {
        (1, vec![0; 4])
    };
    give(with(|rt| {
        (rt.images).add_bytes(Kind::Pixels(width as i32), &colors)
    }))
}

/// A picture from numbers, in rows of `width`.
///
/// # Safety
/// `data` is a list of `float` of the program.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_image_values(data: *const List<f32>, width: i32) -> *mut Image {
    // SAFETY: the caller promises it.
    unsafe { of_data(Kind::Values(width), data) }
}

/// # Safety
/// `data` is a list of the program whose items are numbers.
unsafe fn of_data<T>(kind: Kind, data: *const List<T>) -> *mut Image {
    // SAFETY: the caller promises it. Data that is static lives as long as the program.
    let (bytes, is_static) = unsafe {
        let items = List::items(data);
        (
            std::slice::from_raw_parts::<'static, u8>(items.as_ptr().cast(), size_of_val(items)),
            is_static(data),
        )
    };
    give(with(|rt| {
        if is_static {
            rt.images.add_static(kind, bytes)
        } else {
            rt.images.add_bytes(kind, bytes)
        }
    }))
}

/// `==` for pictures: from the same address, or the same bytes.
///
/// # Safety
/// Both were made here, and somebody has them.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_image_eq(a: *const Image, b: *const Image) -> bool {
    // SAFETY: the caller promises it.
    unsafe { (*a).number == (*b).number }
}

/// The same number for pictures that are the same.
///
/// # Safety
/// `image` was made here, and somebody has it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_image_hash(image: *const Image) -> u32 {
    // SAFETY: the caller promises it. Neighbours should not end up beside each other in a map.
    unsafe { (*image).number.wrapping_mul(0x9E37_79B1) }
}

/// The program doesn't have the picture any more. Nodes that show it do.
///
/// # Safety
/// `image` was made here, and this is the only call for it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mos_image_free(image: *mut Image) {
    // SAFETY: the caller promises it.
    let number = unsafe {
        let number = (*image).number;
        mos_free(image.cast(), size_of::<Image>());
        number
    };
    with(|rt| rt.images.drop(number));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_in_addresses() {
        assert_eq!(from_base64("TW9z\nYWlj").unwrap(), b"Mosaic");
        assert_eq!(from_base64("TW8=").unwrap(), b"Mo");
        assert_eq!(from_base64("-_8").unwrap(), [0xfb, 0xff]);
        assert!(from_base64("TW!8").is_none());
        assert_eq!(percent_decoded("%3Csvg%3e 100%"), b"<svg> 100%");
    }

    #[test]
    fn numbers_are_shared_and_freed() {
        let mut images = Images::default();
        let source = || State::New(Source::Address("a".into()));
        let name = || Name::Address("a".into());
        let first = images.add(name(), source);
        assert_eq!(images.add(name(), source), first);
        let other = images.add(Name::Address("b".into()), source);
        assert_ne!(first, other);
        let nobody = HashSet::new();
        images.drop(first);
        assert!(images.forget(&nobody).is_empty());
        images.drop(first);
        // Somebody wants it again before it is forgotten.
        assert_eq!(images.add(name(), source), first);
        assert!(images.forget(&nobody).is_empty());
        images.drop(first);
        assert!(images.forget(&HashSet::from([first])).is_empty());
        assert_eq!(images.forget(&nobody), [first]);
        assert_ne!(images.add(name(), source), first);
    }

    #[test]
    fn the_same_bytes_are_the_same_picture() {
        static DATA: [u8; 6] = *b"abcabc";
        let mut images = Images::default();
        let first = images.add_bytes(Kind::File, b"abc");
        assert_eq!(images.add_static(Kind::File, &DATA[..3]), first);
        assert_eq!(images.add_static(Kind::File, &DATA[..3]), first);
        assert_eq!(images.add_static(Kind::File, &DATA[3..]), first);
        assert_ne!(images.add_bytes(Kind::File, b"abd"), first);
        assert_ne!(images.add_bytes(Kind::File, b"ab"), first);
        let nobody = HashSet::new();
        (0..3).for_each(|_| images.drop(first));
        assert!(images.forget(&nobody).is_empty());
        images.drop(first);
        assert_eq!(images.forget(&nobody), [first]);
        // Nothing still leads to the number that is gone.
        let again = images.add_static(Kind::File, &DATA[..3]);
        assert_ne!(again, first);
        assert_eq!(images.add_bytes(Kind::File, b"abc"), again);
    }

    #[test]
    fn pictures_from_numbers_are_there_at_once() {
        static DATA: [u8; 16] = [255, 0, 0, 255, 0, 0, 255, 51, 1, 2, 3, 0, 9, 9, 9, 255];
        let mut images = Images::default();
        let wide = images.add_static(Kind::Pixels(2), &DATA);
        assert_eq!(images.add_bytes(Kind::Pixels(2), &DATA), wide);
        // The same numbers in other rows, or as a file, are something else.
        let high = images.add_static(Kind::Pixels(1), &DATA);
        assert!(high != wide && images.add_static(Kind::File, &DATA) != wide);
        let of = |number: u32| {
            let picture = images.picture(ImageRef(number)).unwrap();
            let pixmap = picture.image.pixmap();
            let pixels = pixmap.pixels().to_vec();
            (pixmap.width(), pixmap.height(), pixels)
        };
        let pixels = vec![0xff00_00ff, 0x3333_0000, 0, 0xff09_0909];
        assert_eq!(of(wide), (2, 2, pixels.clone()));
        assert_eq!(of(high), (1, 4, pixels));
        for (width, count) in [(3, 16), (0, 16), (-1, 16), (2, 15), (2, 0), (0, 0)] {
            let broken = images.add_bytes(Kind::Pixels(width), &DATA[..count]);
            assert!(images.picture(ImageRef(broken)).is_none());
        }
    }
}
