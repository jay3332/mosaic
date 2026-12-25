//! Textures on which layers and copies are painted, several next to each other.

use mosaic_paint::IRect;

use crate::device::{Device, Format, Target, Texture, TextureInfo};

/// Sheets that are much too large for so many frames are replaced by smaller ones.
const PATIENCE: u32 = 120;

/// Where something goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Place {
    pub page: u32,
    pub x: i32,
    pub y: i32,
}

impl Place {
    /// The pixels of something of this size.
    pub fn area(&self, width: usize, height: usize) -> IRect {
        IRect::new(self.x, self.y, width as i32, height as i32)
    }
}

/// Position up to which a sheet is used.
#[derive(Clone, Copy, Default)]
pub(crate) struct Mark {
    page: u32,
    x: u32,
    y: u32,
    /// Height of the current row.
    row: u32,
}

/// A texture, or none yet.
#[derive(Default)]
struct Room {
    texture: Option<Texture>,
    width: u32,
    height: u32,
    /// For how many frames it has been much larger than what they needed.
    idle: u32,
}

impl Room {
    fn fits(&self, (width, height): (u32, u32)) -> bool {
        self.width >= width && self.height >= height
    }

    fn free(&mut self, device: &mut dyn Device) {
        if let Some(texture) = std::mem::take(self).texture {
            device.free_texture(texture);
        }
    }
}

#[derive(Default)]
struct Page {
    room: Room,
    /// The one before, if that has another shape. Two windows, or two parts of one, may need both by turns.
    other: Room,
    /// How long that wasn't needed.
    rest: u32,
    /// What this frame needs.
    needs: (u32, u32),
}

/// Textures that are filled from the top in rows.
#[derive(Default)]
pub(crate) struct Sheet {
    at: Mark,
    pages: Vec<Page>,
    limit: u32,
    width: u32,
}

impl Sheet {
    /// Starts a frame. `width` is a usual length of rows, and `limit` the largest size of a texture.
    pub fn begin(&mut self, width: u32, limit: u32) {
        self.at = Mark::default();
        (self.width, self.limit) = (width.clamp(256, limit.max(256)), limit);
        for page in &mut self.pages {
            page.needs = (0, 0);
        }
    }

    /// What is used so far.
    pub fn mark(&self) -> Mark {
        self.at
    }

    /// Uses everything after `mark` again.
    pub fn reset(&mut self, mark: Mark) {
        self.at = mark;
    }

    /// Finds room for something that isn't larger than the limit.
    pub fn place(&mut self, width: usize, height: usize) -> Place {
        let width = (width as u32).min(self.limit);
        let height = (height as u32).min(self.limit);
        let at = &mut self.at;
        if at.x > 0 && at.x + width > self.width {
            (at.x, at.y, at.row) = (0, at.y + at.row, 0);
        }
        if at.y > 0 && at.y + height > self.limit {
            *at = Mark {
                page: at.page + 1,
                ..Mark::default()
            };
        }
        let place = Place {
            page: at.page,
            x: at.x as i32,
            y: at.y as i32,
        };
        at.x += width;
        at.row = at.row.max(height);
        while self.pages.len() <= at.page as usize {
            self.pages.push(Page::default());
        }
        let needs = &mut self.pages[at.page as usize].needs;
        *needs = (needs.0.max(at.x), needs.1.max(at.y + height));
        place
    }

    /// Makes textures for everything that has been placed since the start of the frame.
    pub fn prepare(&mut self, format: Format, device: &mut dyn Device) {
        for page in &mut self.pages {
            let (width, height) = page.needs;
            if !page.room.fits(page.needs) && page.other.fits(page.needs) {
                std::mem::swap(&mut page.room, &mut page.other);
                page.rest = 0;
            }
            page.rest = (page.rest + 1).min(PATIENCE);
            if page.rest == PATIENCE {
                page.other.free(device);
            }
            let room = &mut page.room;
            let (has, needs) = (room.width * room.height, width * height);
            let fits = room.fits(page.needs);
            room.idle = if fits && has > needs.saturating_mul(4).max(256 * 256) {
                room.idle + 1
            } else {
                0
            };
            if fits && room.idle < PATIENCE {
                continue;
            }
            // What fitted before may come again. But something wide after something tall must not need both.
            let both = (width.max(room.width), height.max(room.height));
            let keep = !fits && both.0 * both.1 <= needs.saturating_mul(2).max(1 << 20);
            let (width, height) = if keep { both } else { (width, height) };
            if !fits && !keep {
                std::mem::swap(room, &mut page.other);
                page.rest = 0;
            }
            room.free(device);
            let round = |v: u32| v.next_multiple_of(64).min(self.limit);
            (room.width, room.height) = (round(width), round(height));
            if needs > 0 {
                let info = TextureInfo::new(room.width, room.height, format);
                room.texture = Some(device.texture(&info));
            }
        }
    }

    pub fn texture(&self, page: u32) -> Option<Texture> {
        self.pages.get(page as usize)?.room.texture
    }

    pub fn target(&self, page: u32) -> Option<Target> {
        self.texture(page).map(Target::Texture)
    }

    pub fn pages(&self) -> u32 {
        self.pages.len() as u32
    }

    pub fn clear(&mut self, device: &mut dyn Device) {
        for mut page in self.pages.drain(..) {
            page.room.free(device);
            page.other.free(device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;

    /// Windows, or parts of one, may need other shapes by turns.
    #[test]
    fn textures_are_not_made_in_every_frame() {
        let mut device = Fake::new();
        let mut sheet = Sheet::default();
        let mut frame = |width: usize, height: usize, device: &mut Fake| {
            sheet.begin(width as u32, 16384);
            let place = sheet.place(width, height);
            sheet.prepare(Format::Rgba8, device);
            let size = device.size(sheet.texture(place.page).unwrap()).unwrap();
            assert!(size.0 >= width as u32 && size.1 >= height as u32);
        };
        for _ in 0..200 {
            frame(2800, 120, &mut device);
            frame(500, 1800, &mut device);
        }
        let both = 4 * (2816 * 128 + 512 * 1856);
        assert_eq!((device.made, device.bytes()), (2, both));
        // One of them is closed.
        for _ in 0..PATIENCE {
            frame(500, 1800, &mut device);
        }
        assert_eq!((device.made, device.bytes()), (2, 4 * 512 * 1856));
        // Another one follows its size.
        for i in 0..100 {
            frame(500 + 10 * i, 1800 - 10 * i, &mut device);
        }
        assert!(device.made < 20, "{}", device.made);
    }

    /// A window that was large doesn't keep that because another one needs something else in between.
    #[test]
    fn each_texture_becomes_smaller_by_itself() {
        let mut device = Fake::new();
        let mut sheet = Sheet::default();
        let mut frame = |width: usize, height: usize, device: &mut Fake| {
            sheet.begin(width as u32, 16384);
            sheet.place(width, height);
            sheet.prepare(Format::Rgba8, device);
        };
        for i in 0..2 * PATIENCE {
            let (width, height) = if i < 10 { (3800, 1000) } else { (800, 60) };
            frame(width, height, &mut device);
            frame(500, 1800, &mut device);
        }
        assert!(device.bytes() < 4 * 1024 * 2048, "{}", device.bytes());
    }

    #[test]
    fn nothing_overlaps() {
        let mut sheet = Sheet::default();
        sheet.begin(1000, 2048);
        let mut all: Vec<(Place, IRect)> = Vec::new();
        for i in 0..200_usize {
            let (width, height) = (40 + i * 37 % 900, 20 + i * 53 % 400);
            let place = sheet.place(width, height);
            let area = place.area(width, height);
            assert!(area.right <= 2048 && area.bottom <= 2048);
            for (other, b) in &all {
                assert!(other.page != place.page || area.intersect(b).is_empty());
            }
            all.push((place, area));
        }
        assert!(sheet.pages() > 1);
        let mark = sheet.mark();
        let place = sheet.place(100, 100);
        sheet.reset(mark);
        assert_eq!(sheet.place(100, 100), place);
    }
}
