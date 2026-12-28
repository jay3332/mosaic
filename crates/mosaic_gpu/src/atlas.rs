//! Many small pictures in few textures.
//!
//! A page is divided into shelves, on which things of similar height stand next to each other. When there is no more
//! room, the page grows; its contents stay where they are. Shelves on which nothing has been used for a while are
//! emptied for new things. What is very large gets a page of its own. Nothing goes away that the current frame uses.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use mosaic_paint::IRect;

use crate::device::{Device, Filter, Format, Target, Texture, TextureInfo};

/// Size of a new page.
const FIRST: u32 = 512;
/// Pages don't grow beyond this. What is larger gets one that is as large as itself.
const LARGEST: u32 = 4096;
/// Bytes of such pages that are kept although a frame didn't use them.
const SPARE: usize = 64 << 20;
/// After so many frames without being used, things make room before the page grows.
const OLD: u64 = 120;
/// How often to look for pages that are much too large for what is used, in frames.
const LOOK: u64 = 1000;

/// Spreads keys, which are unique but may be consecutive.
#[derive(Default)]
pub(crate) struct Spread(u64);

impl Hasher for Spread {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(b.into());
        }
    }

    fn write_u64(&mut self, v: u64) {
        let v = (self.0 ^ v).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = v ^ (v >> 32);
    }
}

type Table<T> = HashMap<u64, T, BuildHasherDefault<Spread>>;

/// Part of a thing that is painted at its place: from the atlas, or completely covered.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Piece {
    /// Relative to the thing's origin.
    pub area: IRect,
    /// First pixel in the page, if it isn't completely covered.
    pub at: Option<(i32, i32)>,
}

/// Something in the atlas.
pub(crate) struct Entry {
    pub page: u16,
    shelf: u16,
    /// Its first pixel.
    pub at: (i32, i32),
    /// Whether it has been cut up, and where its parts go then.
    pub cut: bool,
    pub pieces: Box<[Piece]>,
    /// The pixels, for things that may be combined with others later.
    pub pixels: Box<[u8]>,
}

struct Shelf {
    y: u32,
    height: u32,
    /// First free column.
    end: u32,
    used: u64,
}

struct Page {
    texture: Option<Texture>,
    /// Size of the texture, which grows only when the frame is sent.
    made: (u32, u32),
    width: u32,
    height: u32,
    /// Whether it is for a single thing.
    own: bool,
    /// From top to bottom.
    shelves: Vec<Shelf>,
}

impl Page {
    fn new(width: u32, height: u32, own: bool) -> Self {
        Self {
            texture: None,
            made: (0, 0),
            width,
            height,
            own,
            shelves: Vec::new(),
        }
    }

    fn pixels(&self) -> usize {
        self.width as usize * self.height as usize
    }

    /// When something on it was used last.
    fn used(&self) -> u64 {
        self.shelves.iter().map(|s| s.used).max().unwrap_or(0)
    }

    fn bottom(&self) -> u32 {
        self.shelves.last().map_or(0, |s| s.y + s.height)
    }

    /// Finds room on a shelf.
    fn fit(&mut self, width: u32, height: u32, now: u64) -> Option<(usize, u32, u32)> {
        if width > self.width || height > self.height {
            return None;
        }
        let best = |shelves: &[Shelf], most: u32| {
            let fits =
                |s: &Shelf| s.height >= height && s.height <= most && s.end + width <= self.width;
            let all = shelves.iter().enumerate().filter(|(_, s)| fits(s));
            all.min_by_key(|(_, s)| s.height).map(|(i, _)| i)
        };
        let bottom = self.bottom();
        let i = best(&self.shelves, height + height / 4 + 4).or_else(|| {
            // A little higher, so that it is right for more things.
            let step = if height < 32 { 4 } else { 16 };
            let high = height.next_multiple_of(step).min(self.height - bottom);
            if high < height {
                return best(&self.shelves, u32::MAX);
            }
            self.shelves.push(Shelf {
                y: bottom,
                height: high,
                end: 0,
                used: now,
            });
            Some(self.shelves.len() - 1)
        })?;
        let shelf = &mut self.shelves[i];
        let x = shelf.end;
        shelf.end += width;
        shelf.used = now;
        Some((i, x, shelf.y))
    }

    /// Empties shelves that haven't been used since `since`, one or several next to each other, until there is room for
    /// something of this height. Returns which.
    fn empty(&mut self, height: u32, since: u64) -> Option<std::ops::Range<usize>> {
        let mut best: Option<(u64, std::ops::Range<usize>)> = None;
        for first in 0..self.shelves.len() {
            let (mut high, mut used) = (0, 0);
            for (i, s) in self.shelves.iter().enumerate().skip(first) {
                if s.used >= since {
                    break;
                }
                high += s.height;
                used = used.max(s.used);
                if high >= height {
                    if best.as_ref().is_none_or(|b| used < b.0) {
                        best = Some((used, first..i + 1));
                    }
                    break;
                }
            }
        }
        let (_, range) = best?;
        let run = &mut self.shelves[range.clone()];
        let high = run.iter().map(|s| s.height).sum();
        let mut y = run[0].y;
        // Shelves keep their numbers: the first gets what is needed, the second the rest, and others nothing.
        let mut heights = [height, high - height].into_iter();
        if run.len() == 1 {
            heights = [high, 0].into_iter();
        }
        for s in run {
            (s.y, s.height, s.end) = (y, heights.next().unwrap_or(0), 0);
            y += s.height;
        }
        Some(range)
    }
}

/// Pixels to be sent to a page.
struct Pending {
    page: u16,
    area: IRect,
    /// Position of the first byte.
    at: usize,
}

/// Sorts by place, by Shell's method: what the library has would take 3 kB more.
fn sort(pending: &mut [Pending]) {
    let place = |p: &Pending| (p.page, p.area.top, p.area.left);
    let mut gap = pending.len() / 2;
    while gap > 0 {
        for i in gap..pending.len() {
            let mut at = i;
            while at >= gap && place(&pending[at]) < place(&pending[at - gap]) {
                pending.swap(at, at - gap);
                at -= gap;
            }
        }
        gap /= 2;
    }
}

/// Textures with many small pictures, which are found by numbers.
pub(crate) struct Atlas {
    format: Format,
    filter: Filter,
    /// Bytes per pixel.
    size: usize,
    limit: u32,
    pages: Vec<Page>,
    table: Table<Entry>,
    pending: Vec<Pending>,
    bytes: Vec<u8>,
    gathered: Vec<u8>,
    now: u64,
}

impl Atlas {
    /// `limit` is the largest size of a texture.
    pub fn new(format: Format, limit: u32) -> Self {
        Self {
            format,
            filter: Filter::Linear,
            size: if format == Format::R8 { 1 } else { 4 },
            limit,
            pages: Vec::new(),
            table: Table::default(),
            pending: Vec::new(),
            bytes: Vec::new(),
            gathered: Vec::new(),
            // So that everything can be older than something.
            now: 2 * OLD,
        }
    }

    /// The same for pictures whose pixels keep their edges when they are enlarged.
    pub fn hard(self) -> Self {
        Self {
            filter: Filter::Nearest,
            ..self
        }
    }

    /// Finds something, which then stays at least for this frame.
    pub fn get(&mut self, key: u64) -> Option<&Entry> {
        let entry = self.table.get(&key)?;
        let page = &mut self.pages[usize::from(entry.page)];
        page.shelves[usize::from(entry.shelf)].used = self.now;
        Some(entry)
    }

    /// Finds something again that has been used in this frame already.
    pub fn peek(&self, key: u64) -> Option<&Entry> {
        self.table.get(&key)
    }

    /// Like `peek`, to change it.
    pub fn peek_mut(&mut self, key: u64) -> Option<&mut Entry> {
        self.table.get_mut(&key)
    }

    /// Makes room for something. Nothing if it is larger than a texture can be.
    ///
    /// Its pixels are those that [`Atlas::pixels`] receives before anything else is added.
    pub fn add(&mut self, key: u64, width: u32, height: u32) -> Option<&mut Entry> {
        if width.max(height) > self.limit {
            return None;
        }
        let (page, shelf, x, y) = self.place(width.max(1), height.max(1));
        let entry = Entry {
            page: page as u16,
            shelf: shelf as u16,
            at: (x as i32, y as i32),
            cut: false,
            pieces: Box::default(),
            pixels: Box::default(),
        };
        self.pending.push(Pending {
            page: page as u16,
            area: IRect::new(x as i32, y as i32, width as i32, height as i32),
            at: self.bytes.len(),
        });
        self.table.insert(key, entry);
        self.table.get_mut(&key)
    }

    /// Adds pixels of what has been added last.
    pub fn pixels(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn place(&mut self, width: u32, height: u32) -> (usize, usize, u32, u32) {
        let now = self.now;
        let most = self.limit.min(LARGEST);
        if width.max(height) > most {
            return (self.own_page(width, height), 0, 0, 0);
        }
        let fit = |pages: &mut [Page]| {
            let mut pages = pages.iter_mut().enumerate().filter(|(_, page)| !page.own);
            pages.find_map(|(i, page)| {
                let (shelf, x, y) = page.fit(width, height, now)?;
                Some((i, shelf, x, y))
            })
        };
        if let Some(found) = fit(&mut self.pages) {
            return found;
        }
        // What is old makes room first, then the last page grows, and then whatever this frame doesn't use goes.
        for since in [now - OLD, now] {
            for (i, page) in self.pages.iter_mut().enumerate() {
                if width > page.width || page.own {
                    continue;
                }
                if let Some(empty) = page.empty(height, since) {
                    self.table.retain(|_, e| {
                        usize::from(e.page) != i || !empty.contains(&usize::from(e.shelf))
                    });
                    if let Some((shelf, x, y)) = page.fit(width, height, now) {
                        return (i, shelf, x, y);
                    }
                }
            }
            let mut pages = self.pages.iter_mut().enumerate();
            if let Some((i, page)) = pages.rfind(|(_, page)| !page.own) {
                let before = page.width;
                while page.width < most {
                    page.width = (page.width * 2).min(most);
                    page.height = page.width;
                    if let Some((shelf, x, y)) = page.fit(width, height, now) {
                        return (i, shelf, x, y);
                    }
                }
                (page.width, page.height) = (before, before);
            }
        }
        let size = width.max(height).next_power_of_two();
        let size = size.max(FIRST).min(most);
        let mut page = Page::new(size, size, false);
        let (shelf, x, y) = page.fit(width, height, now).unwrap_or_default();
        self.pages.push(page);
        (self.pages.len() - 1, shelf, x, y)
    }

    /// Finds a page for something of this size alone.
    fn own_page(&mut self, width: u32, height: u32) -> usize {
        // One that was as large and hasn't been used in this frame, for example by an earlier picture of an animation.
        let same =
            |p: &Page| p.own && p.used() < self.now && (p.width, p.height) == (width, height);
        let i = match self.pages.iter().position(same) {
            Some(i) => i,
            None => {
                let gone = |p: &Page| p.own && p.width == 0;
                let page = Page::new(width, height, true);
                if let Some(i) = self.pages.iter().position(gone) {
                    self.pages[i] = page;
                    i
                } else {
                    self.pages.push(page);
                    self.pages.len() - 1
                }
            }
        };
        self.empty_page(i);
        self.pages[i].shelves.push(Shelf {
            y: 0,
            height,
            end: width,
            used: self.now,
        });
        i
    }

    fn empty_page(&mut self, i: usize) {
        self.pages[i].shelves.clear();
        self.table.retain(|_, e| usize::from(e.page) != i);
    }

    /// Frees pages with a single thing that hasn't been used for a while, or if they take much memory.
    fn free_pages(&mut self, device: &mut dyn Device) {
        loop {
            let own = self.pages.iter().enumerate();
            let own = own.filter(|(_, p)| p.own && p.width > 0 && p.used() < self.now);
            let bytes: usize = own.clone().map(|(_, p)| p.pixels() * self.size).sum();
            let Some((i, page)) = own.min_by_key(|(_, p)| p.used()) else {
                break;
            };
            if page.used() + OLD > self.now && bytes <= SPARE {
                break;
            }
            self.empty_page(i);
            // Other pages keep their numbers.
            let page = std::mem::replace(&mut self.pages[i], Page::new(0, 0, true));
            if let Some(texture) = page.texture {
                device.free_texture(texture);
            }
        }
    }

    /// The texture of a page, once the frame has been sent.
    pub fn texture(&self, page: u16) -> Option<Texture> {
        self.pages.get(usize::from(page))?.texture
    }

    /// Sends new pixels to the device. Returns the number of bytes.
    pub fn send(&mut self, device: &mut dyn Device) -> usize {
        self.free_pages(device);
        for page in &mut self.pages {
            let size = (page.width, page.height);
            if page.made == size || page.shelves.is_empty() {
                continue;
            }
            let texture = device.texture(&TextureInfo {
                filter: self.filter,
                ..TextureInfo::new(size.0, size.1, self.format)
            });
            if let Some(old) = page.texture.replace(texture) {
                let all = IRect::new(0, 0, page.made.0 as i32, page.made.1 as i32);
                device.copy(Target::Texture(old), all, Target::Texture(texture), (0, 0));
                device.free_texture(old);
            }
            page.made = size;
        }
        // Neighbors go together.
        sort(&mut self.pending);
        let mut sent = 0;
        let mut rest = &self.pending[..];
        while let Some(first) = rest.first() {
            let mut all = first.area;
            let mut n = 1;
            for next in &rest[1..] {
                let joins = next.page == first.page
                    && next.area.top == all.top
                    && next.area.left == all.right;
                if !joins {
                    break;
                }
                all.right = next.area.right;
                all.bottom = all.bottom.max(next.area.bottom);
                n += 1;
            }
            let (parts, more) = rest.split_at(n);
            rest = more;
            let Some(texture) = self.pages[usize::from(first.page)].texture else {
                continue;
            };
            let size = all.width() * all.height() * self.size;
            if n == 1 {
                let bytes = &self.bytes[first.at..][..size];
                device.write_texture(texture, 0, all, bytes);
            } else {
                let stride = all.width() * self.size;
                self.gathered.clear();
                self.gathered.resize(size, 0);
                for part in parts {
                    let width = part.area.width() * self.size;
                    let left = (part.area.left - all.left) as usize * self.size;
                    let rows = self.gathered.chunks_exact_mut(stride);
                    let from = self.bytes[part.at..].chunks_exact(width.max(1));
                    for (to, from) in rows.zip(from).take(part.area.height()) {
                        to[left..left + width].copy_from_slice(from);
                    }
                }
                device.write_texture(texture, 0, all, &self.gathered);
            }
            sent += size;
        }
        self.pending.clear();
        self.bytes.clear();
        // After something large, such as a picture, the memory isn't needed again soon.
        self.bytes.shrink_to(1 << 20);
        self.gathered.shrink_to(1 << 20);
        sent
    }

    /// Ends a frame. Now and then, pages of which only a small part is still used start anew: what is needed is made
    /// again, and they are only as large as that then.
    pub fn next(&mut self, device: &mut dyn Device) {
        if !self.pending.is_empty() {
            // Nothing of this frame was painted, but later ones count on what is new in it.
            self.send(device);
        }
        self.now += 1;
        if !self.now.is_multiple_of(LOOK) {
            return;
        }
        let since = self.now - LOOK;
        for i in 0..self.pages.len() {
            let page = &self.pages[i];
            let used = page.shelves.iter().filter(|s| s.used >= since);
            let high: u32 = used.map(|s| s.height).sum();
            if page.own || page.width <= 2 * FIRST || high > page.height / 8 {
                continue;
            }
            self.empty_page(i);
            let page = std::mem::replace(&mut self.pages[i], Page::new(FIRST, FIRST, false));
            if let Some(texture) = page.texture {
                device.free_texture(texture);
            }
        }
    }

    /// Frees everything.
    pub fn clear(&mut self, device: &mut dyn Device) {
        for texture in self.pages.drain(..).filter_map(|p| p.texture) {
            device.free_texture(texture);
        }
        self.table = Table::default();
        self.pending = Vec::new();
        self.bytes = Vec::new();
        self.gathered = Vec::new();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;

    /// Xorshift.
    struct Random(u64);

    impl Random {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) % n
        }
    }

    /// How large the thing with this key is. Most are like letters, and few are larger than a page.
    fn size(key: u64) -> (u32, u32) {
        let r = &mut Random(key.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let kind = r.below(400);
        let mut up_to = |n: u64| 1 + r.below(n) as u32;
        match kind {
            0 => (up_to(6000), up_to(20)),
            1 => (up_to(20), up_to(6000)),
            2..6 => (up_to(2100), up_to(30)),
            6..10 => (up_to(700), up_to(700)),
            10..60 => (up_to(200), up_to(150)),
            _ => (up_to(40), up_to(40)),
        }
    }

    fn pixels(key: u64) -> Vec<u8> {
        let (width, height) = size(key);
        let r = &mut Random(!key | 1);
        (0..width * height).map(|_| r.below(256) as u8).collect()
    }

    /// Uses a thing, which is made if it isn't there.
    fn take(atlas: &mut Atlas, key: u64, (width, height): (u32, u32), pixels: &[u8]) {
        if atlas.get(key).is_none() {
            assert!(atlas.add(key, width, height).is_some());
            atlas.pixels(pixels);
        }
    }

    #[test]
    fn what_is_not_sent_yet_keeps_its_place() {
        let mut device = Fake::new();
        let mut atlas = Atlas::new(Format::R8, 4096);
        // A page that is larger than a new one, and hardly used when it is looked at.
        while !atlas.now.is_multiple_of(LOOK) {
            take(&mut atlas, 1, (1000, 8), &[1; 8000]);
            atlas.send(&mut device);
            atlas.next(&mut device);
        }
        // It grows for a picture of which nothing is wanted.
        take(&mut atlas, 2, (2000, 8), &[2; 16000]);
        atlas.next(&mut device);
        take(&mut atlas, 3, (400, 8), &[3; 3200]);
        atlas.send(&mut device);
        for (key, width, value) in [(1, 1000, 1), (2, 2000, 2), (3, 400, 3)] {
            let Some(entry) = atlas.peek(key) else {
                continue;
            };
            let area = IRect::new(entry.at.0, entry.at.1, width, 8);
            let texture = atlas.texture(entry.page).unwrap();
            let is = device.part(texture, area);
            assert!(is.iter().all(|&v| v == value), "{key}");
        }
        assert!(atlas.peek(3).is_some());
    }

    /// A page doesn't become larger if that doesn't make enough room.
    #[test]
    fn pages_do_not_grow_in_vain() {
        let mut device = Fake::new();
        let mut atlas = Atlas::new(Format::R8, 4096);
        for key in 0..2 {
            take(&mut atlas, key, (1100, 600), &[1; 660_000]);
        }
        take(&mut atlas, 3, (20, 3000), &[2; 60_000]);
        atlas.send(&mut device);
        assert_eq!(device.bytes(), (2048 * 2048) + (4096 * 4096));
    }

    /// After text has become large and small again, the page isn't kept for a few letters.
    #[test]
    fn a_page_with_little_on_it_starts_anew() {
        let mut device = Fake::new();
        let mut atlas = Atlas::new(Format::R8, 16384);
        let mut frame = |zoom: u64, device: &mut Fake| {
            for letter in 0..40 {
                let (width, height) = (8 + letter % 9, 9 + letter % 7);
                let size = |v: u64| (v * (20 + zoom) / 20) as u32;
                let size = (size(width), size(height));
                let pixels = vec![letter as u8; (size.0 * size.1) as usize];
                take(&mut atlas, zoom * 100 + letter + 1, size, &pixels);
            }
            atlas.send(device);
            atlas.next(device);
        };
        for zoom in (0..70).chain((0..70).rev()) {
            frame(10 * zoom, &mut device);
        }
        assert!(device.bytes() >= 4096 * 4096);
        for _ in 0..2 * LOOK {
            frame(0, &mut device);
        }
        assert!(device.bytes() <= 512 * 512, "{}", device.bytes());
    }

    /// Whatever happens to the pages, the pixels of what a frame uses must be where they are said to be.
    #[test]
    fn everything_stays_where_it_is() {
        for limit in [1024, 4096, 16384] {
            let mut device = Fake::new();
            let mut atlas = Atlas::new(Format::R8, limit);
            let r = &mut Random(u64::from(limit));
            // Long enough for a look at all of them.
            for frame in 0..LOOK + 200 {
                // Sometimes much is new.
                let new = [0, 3, 12, 80][[0, 0, 1, 1, 1, 1, 2, 3][r.below(8) as usize]];
                let mut used = Vec::new();
                for i in 0..r.below(20) + new {
                    let key = if i < new {
                        1_000_000 + frame * 100 + i
                    } else {
                        // Things that are used for some time.
                        1 + frame / 40 * 5 + r.below(100)
                    };
                    let (width, height) = size(key);
                    if atlas.get(key).is_none() {
                        let is_there = atlas.add(key, width, height).is_some();
                        assert_eq!(is_there, width.max(height) <= limit);
                        if !is_there {
                            continue;
                        }
                        atlas.pixels(&pixels(key));
                    }
                    used.push(key);
                }
                match r.below(20) {
                    // A picture that isn't finished.
                    0 | 1 => continue,
                    // One of which nothing is wanted.
                    2 | 3 => {}
                    4..15 => _ = atlas.send(&mut device),
                    _ => {
                        atlas.send(&mut device);
                        for &key in &used {
                            let ((width, height), entry) = (size(key), atlas.peek(key).unwrap());
                            let ((x, y), texture) = (entry.at, atlas.texture(entry.page).unwrap());
                            let area = IRect::new(x, y, width as i32, height as i32);
                            let is_right = device.part(texture, area) == pixels(key);
                            assert!(is_right, "{limit}: {key} in frame {frame} at {area:?}");
                        }
                    }
                }
                atlas.next(&mut device);
                if r.below(500) == 0 {
                    atlas.clear(&mut device);
                    assert_eq!(device.bytes(), 0);
                }
            }
        }
    }
}
