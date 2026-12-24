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

struct Page {
    texture: Option<Texture>,
    width: u32,
    height: u32,
    /// What this frame needs.
    needs: (u32, u32),
    /// How long that has been much less than there is.
    idle: u32,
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
            self.pages.push(Page {
                texture: None,
                width: 0,
                height: 0,
                needs: (0, 0),
                idle: 0,
            });
        }
        let needs = &mut self.pages[at.page as usize].needs;
        *needs = (needs.0.max(at.x), needs.1.max(at.y + height));
        place
    }

    /// Makes textures for everything that has been placed since the start of the frame.
    pub fn prepare(&mut self, format: Format, device: &mut dyn Device) {
        for page in &mut self.pages {
            let (width, height) = page.needs;
            let (has, needs) = (page.width * page.height, width * height);
            let fits = page.width >= width && page.height >= height;
            page.idle = if fits && has > needs.saturating_mul(4).max(256 * 256) {
                page.idle + 1
            } else {
                0
            };
            if fits && page.idle < PATIENCE {
                continue;
            }
            if let Some(texture) = page.texture.take() {
                device.free_texture(texture);
            }
            // What fitted before may come again. But something wide after something tall must not need both.
            let both = (width.max(page.width), height.max(page.height));
            let keep = !fits && both.0 * both.1 <= needs.saturating_mul(2).max(1 << 20);
            let (width, height) = if keep { both } else { (width, height) };
            let round = |v: u32| v.next_multiple_of(64).min(self.limit);
            (page.width, page.height) = (round(width), round(height));
            page.idle = 0;
            if needs > 0 {
                let info = TextureInfo::new(page.width, page.height, format);
                page.texture = Some(device.texture(&info));
            }
        }
    }

    pub fn texture(&self, page: u32) -> Option<Texture> {
        self.pages.get(page as usize)?.texture
    }

    pub fn target(&self, page: u32) -> Option<Target> {
        self.texture(page).map(Target::Texture)
    }

    pub fn pages(&self) -> u32 {
        self.pages.len() as u32
    }

    pub fn clear(&mut self, device: &mut dyn Device) {
        for texture in self.pages.drain(..).filter_map(|p| p.texture) {
            device.free_texture(texture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
