//! A device for tests that keeps the pixels of textures in memory and can't paint, so that it needs no driver.

use mosaic_paint::IRect;

use crate::device::{
    Buffer, BufferKind, Device, Draw, Format, Info, Pass, Pipeline, PipelineInfo, Target, Texture,
    TextureInfo,
};
use crate::slots::Slots;

pub(crate) struct Fake {
    info: Info,
    textures: Slots<(TextureInfo, Vec<u8>)>,
    /// How many textures have been made.
    pub made: usize,
}

fn pixel_size(format: Format) -> usize {
    match format {
        Format::R8 => 1,
        Format::Rgba8 | Format::Depth => 4,
        Format::Rgba16f => 8,
        Format::Rgba32f => 16,
    }
}

/// Where the rows of an area are in a texture, in bytes. Panics if it isn't completely inside.
fn rows(info: &TextureInfo, area: &IRect) -> impl Iterator<Item = std::ops::Range<usize>> + use<> {
    let all = IRect::new(0, 0, info.width as i32, info.height as i32);
    assert!(all.contains(area), "{area:?} in {all:?}");
    let (size, width) = (pixel_size(info.format), info.width as usize);
    let (left, right) = (area.left as usize, area.right as usize);
    (area.top as usize..area.bottom as usize)
        .map(move |y| (y * width + left) * size..(y * width + right) * size)
}

impl Fake {
    pub fn new() -> Self {
        Self {
            info: Info::default(),
            textures: Slots::new(),
            made: 0,
        }
    }

    /// Bytes of all textures.
    pub fn bytes(&self) -> usize {
        self.textures.all.iter().flatten().map(|t| t.1.len()).sum()
    }

    /// The bytes of a part of a texture.
    pub fn part(&mut self, texture: Texture, area: IRect) -> Vec<u8> {
        let (info, data) = self.textures.get(texture.0).expect("it is there");
        rows(info, &area).flat_map(|r| &data[r]).copied().collect()
    }
}

impl Device for Fake {
    fn info(&self) -> &Info {
        &self.info
    }

    fn is_lost(&mut self) -> bool {
        false
    }

    fn check(&mut self) -> Option<String> {
        None
    }

    fn buffer(&mut self, _: BufferKind, _: u32) -> Buffer {
        unimplemented!()
    }

    fn write_buffer(&mut self, _: Buffer, _: u32, _: &[u8]) {
        unimplemented!()
    }

    fn free_buffer(&mut self, _: Buffer) {
        unimplemented!()
    }

    fn texture(&mut self, info: &TextureInfo) -> Texture {
        assert!(info.width > 0 && info.height > 0, "{info:?}");
        let n = info.width as usize * info.height as usize * pixel_size(info.format);
        self.made += 1;
        // Nothing should rely on zeros.
        Texture(self.textures.add((*info, vec![0xa5; n])))
    }

    fn size(&mut self, texture: Texture) -> Option<(u32, u32)> {
        let (info, _) = self.textures.get(texture.0)?;
        Some((info.width, info.height))
    }

    fn write_texture(&mut self, texture: Texture, _: u32, area: IRect, data: &[u8]) {
        let (info, pixels) = self.textures.get(texture.0).expect("it is there");
        let row = area.width() * pixel_size(info.format);
        assert_eq!(data.len(), row * area.height());
        for (to, from) in rows(info, &area).zip(data.chunks_exact(row.max(1))) {
            pixels[to].copy_from_slice(from);
        }
    }

    fn make_mipmaps(&mut self, _: Texture) {
        unimplemented!()
    }

    fn free_texture(&mut self, texture: Texture) {
        assert!(self.textures.take(texture.0).is_some(), "it is freed twice");
    }

    fn pipeline(&mut self, _: &PipelineInfo) -> Result<Pipeline, String> {
        unimplemented!()
    }

    fn free_pipeline(&mut self, _: Pipeline) {
        unimplemented!()
    }

    fn begin(&mut self, _: &Pass) {
        unimplemented!()
    }

    fn draw(&mut self, _: &Draw) {
        unimplemented!()
    }

    fn end(&mut self) {
        unimplemented!()
    }

    fn copy(&mut self, from: Target, area: IRect, to: Target, at: (i32, i32)) {
        let (Target::Texture(from), Target::Texture(to)) = (from, to) else {
            unimplemented!()
        };
        assert_ne!(from, to);
        let data = self.part(from, area);
        let there = IRect::new(at.0, at.1, area.width() as i32, area.height() as i32);
        self.write_texture(to, 0, there, &data);
    }

    fn read(&mut self, _: Target, _: IRect) -> Vec<u32> {
        unimplemented!()
    }

    fn submit(&mut self) {}
}
