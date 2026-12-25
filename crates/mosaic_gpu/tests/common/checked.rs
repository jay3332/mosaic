//! A device that looks over the renderer's shoulder.

#[path = "../../../../ci/left_out.rs"]
#[allow(clippy::duplicate_mod)] // Tests include this file beside others that have it.
mod left_out;

use left_out::left_out;
use std::cell::RefCell;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::rc::Rc;

use mosaic_gpu::device::{
    Buffer, BufferKind, Draw, Format, MAX_TEXTURES, MAX_UNIFORMS, Pass, Pipeline, PipelineInfo,
    Texture, TextureInfo,
};
use mosaic_gpu::{Device, Gpu, Info, Load, Target};
use mosaic_paint::IRect;

/// What was seen so far.
#[derive(Default, Debug)]
pub struct Seen {
    pub buffers: HashMap<Buffer, u32>,
    pub textures: HashMap<Texture, TextureInfo>,
    pub pipelines: usize,
    /// The most bytes that textures and buffers had at once.
    pub most: usize,
    pub draws: usize,
    /// Whether new textures are left as the driver makes them.
    pub gentle: bool,
    /// All bytes of what is undefined, instead of noise.
    pub fill: Option<u8>,
    /// How many calls there were.
    pub calls: usize,
    /// The context is lost at this call. From then on nothing has an effect, as with a driver.
    pub lost_at: Option<usize>,
    /// The pipeline after so many is refused, as by a driver that doesn't like its shader.
    pub refuse: Option<usize>,
    /// Size and pixels of the window when it was shown last, if anything was painted there.
    pub shown: Option<(u32, u32, Vec<u32>)>,
}

impl Seen {
    /// Bytes of all textures and buffers.
    pub fn bytes(&self) -> usize {
        let pixel = |f| match f {
            Format::R8 => 1,
            Format::Rgba8 | Format::Depth => 4,
            Format::Rgba16f => 8,
            Format::Rgba32f => 16,
        };
        let textures = self.textures.values();
        let textures: usize = textures
            .map(|t| t.width as usize * t.height as usize * pixel(t.format))
            .sum();
        textures + self.buffers.values().map(|b| *b as usize).sum::<usize>()
    }
}

/// Passes all calls on. Panics if one breaks a rule of [`Device`], or if the driver has an error after it. What a new
/// texture has in it is undefined, so this puts noise there.
pub struct Checked {
    inner: Box<dyn Device>,
    info: Info,
    pass: Option<Pass>,
    /// Size of the window, if it was painted on since it was shown.
    window: Option<(u32, u32)>,
    seen: Rc<RefCell<Seen>>,
}

impl Checked {
    pub fn new(inner: Box<dyn Device>, limit: u32, seen: Rc<RefCell<Seen>>) -> Self {
        let mut info = inner.info().clone();
        info.max_texture = info.max_texture.min(limit);
        Self {
            inner,
            info,
            pass: None,
            window: None,
            seen,
        }
    }

    /// Counts a call. Returns whether the context is lost.
    fn is_gone(&mut self) -> bool {
        let mut seen = self.seen.borrow_mut();
        seen.calls += 1;
        seen.lost_at.is_some_and(|at| seen.calls > at)
    }

    /// A name for something that isn't there.
    fn nothing(&self) -> NonZeroU32 {
        NonZeroU32::MIN.saturating_add(1 << 30 | self.seen.borrow().calls as u32)
    }

    fn ok(&mut self, call: &str) {
        if let Some(error) = self.inner.check() {
            panic!("{call}: {error}");
        }
        let mut seen = self.seen.borrow_mut();
        seen.most = seen.most.max(seen.bytes());
    }

    fn room(&self, target: Target) -> IRect {
        let (width, height) = match target {
            Target::Window(width, height) => (width, height),
            Target::Texture(t) => {
                let t = self.seen.borrow().textures[&t];
                (t.width, t.height)
            }
        };
        IRect::new(0, 0, width as i32, height as i32)
    }

    fn notice(&mut self, target: Option<Target>) {
        if let Some(Target::Window(width, height)) = target {
            self.window = Some((width, height));
        }
    }

    fn noise(&mut self, texture: Texture, info: &TextureInfo) {
        if self.seen.borrow().gentle || info.format == Format::Depth || info.samples > 1 {
            return;
        }
        let size = match info.format {
            Format::R8 => 1,
            Format::Rgba8 => 4,
            Format::Rgba16f => 8,
            _ => 16,
        };
        let n = info.width as usize * info.height as usize * size;
        let mut data: Vec<u8> = (0..n)
            .map(|i| ((i as u32).wrapping_mul(2_654_435_761) >> 24) as u8)
            .collect();
        if size > 4 {
            // Something that isn't a number is worst.
            data.fill(255);
        }
        if let Some(byte) = self.seen.borrow().fill {
            data.fill(byte);
        }
        let area = IRect::new(0, 0, info.width as i32, info.height as i32);
        self.inner.write_texture(texture, 0, area, &data);
    }
}

impl Device for Checked {
    fn info(&self) -> &Info {
        &self.info
    }

    fn is_lost(&mut self) -> bool {
        let seen = self.seen.borrow();
        seen.lost_at.is_some_and(|at| seen.calls > at) || self.inner.is_lost()
    }

    fn check(&mut self) -> Option<String> {
        self.inner.check()
    }

    fn buffer(&mut self, kind: BufferKind, size: u32) -> Buffer {
        if self.is_gone() {
            return Buffer(self.nothing());
        }
        assert!(size > 0);
        let buffer = self.inner.buffer(kind, size);
        self.seen.borrow_mut().buffers.insert(buffer, size);
        self.ok("buffer");
        buffer
    }

    fn write_buffer(&mut self, buffer: Buffer, offset: u32, data: &[u8]) {
        if self.is_gone() {
            return;
        }
        let size = self.seen.borrow().buffers[&buffer];
        assert!(offset as usize + data.len() <= size as usize);
        self.inner.write_buffer(buffer, offset, data);
        self.ok("write_buffer");
    }

    fn free_buffer(&mut self, buffer: Buffer) {
        if self.is_gone() {
            return;
        }
        assert!(self.seen.borrow_mut().buffers.remove(&buffer).is_some());
        self.inner.free_buffer(buffer);
        self.ok("free_buffer");
    }

    fn texture(&mut self, info: &TextureInfo) -> Texture {
        if self.is_gone() {
            return Texture(self.nothing());
        }
        assert!(info.width > 0 && info.height > 0, "{info:?}");
        assert!(
            info.width.max(info.height) <= self.info.max_texture,
            "{info:?}"
        );
        let texture = self.inner.texture(info);
        self.seen.borrow_mut().textures.insert(texture, *info);
        self.ok("texture");
        self.noise(texture, info);
        self.ok("noise");
        texture
    }

    fn size(&mut self, texture: Texture) -> Option<(u32, u32)> {
        if self.is_gone() {
            return None;
        }
        self.inner.size(texture)
    }

    fn write_texture(&mut self, texture: Texture, level: u32, area: IRect, data: &[u8]) {
        if self.is_gone() {
            return;
        }
        assert!(self.pass.is_none(), "written during a pass");
        assert!(
            self.room(Target::Texture(texture)).contains(&area),
            "{area:?}"
        );
        self.inner.write_texture(texture, level, area, data);
        self.ok("write_texture");
    }

    fn make_mipmaps(&mut self, texture: Texture) {
        if self.is_gone() {
            return;
        }
        assert!(self.pass.is_none(), "smaller versions made during a pass");
        self.inner.make_mipmaps(texture);
        self.ok("make_mipmaps");
    }

    fn free_texture(&mut self, texture: Texture) {
        if self.is_gone() {
            return;
        }
        assert!(self.seen.borrow_mut().textures.remove(&texture).is_some());
        self.inner.free_texture(texture);
        self.ok("free_texture");
    }

    fn pipeline(&mut self, info: &PipelineInfo) -> Result<Pipeline, String> {
        if self.is_gone() {
            return Err("the context is lost".into());
        }
        let made = self.seen.borrow().pipelines;
        if self
            .seen
            .borrow_mut()
            .refuse
            .take_if(|n| *n == made)
            .is_some()
        {
            return Err("this shader is too difficult".into());
        }
        let made = self.inner.pipeline(info);
        self.seen.borrow_mut().pipelines += 1;
        self.ok("pipeline");
        made
    }

    fn free_pipeline(&mut self, pipeline: Pipeline) {
        if self.is_gone() {
            return;
        }
        self.seen.borrow_mut().pipelines -= 1;
        self.inner.free_pipeline(pipeline);
        self.ok("free_pipeline");
    }

    fn begin(&mut self, pass: &Pass) {
        if self.is_gone() {
            return;
        }
        assert!(self.pass.is_none(), "a pass inside of another one");
        let all = self.room(pass.place().expect("colors or distances"));
        assert!(all.contains(&pass.area), "{pass:?} on {all:?}");
        if pass.load == Load::Discard {
            // As undefined as it gets.
            let fill = self.seen.borrow().fill;
            let color = fill.map_or([1.0, 0.0, 1.0, 1.0], |byte| [f32::from(byte) / 255.0; 4]);
            self.inner.begin(&Pass {
                load: Load::Clear(color),
                ..*pass
            });
        } else {
            self.inner.begin(pass);
        }
        self.pass = Some(*pass);
        self.notice(pass.target);
        self.ok("begin");
    }

    fn draw(&mut self, draw: &Draw) {
        if self.is_gone() {
            return;
        }
        let pass = self.pass.expect("a pass");
        assert!(pass.area.contains(&draw.clip), "{draw:?} in {pass:?}");
        assert!(!draw.clip.is_empty() && draw.count > 0 && draw.instances > 0);
        assert!(draw.uniforms.len() <= MAX_UNIFORMS && draw.textures.len() <= MAX_TEXTURES);
        let finite = draw.uniforms.iter().flatten().all(|v| v.is_finite());
        assert!(finite, "{:?}", draw.uniforms);
        {
            let mut seen = self.seen.borrow_mut();
            for t in draw.textures.iter().flatten() {
                assert!(seen.textures.contains_key(t), "a texture that is gone");
                assert_ne!(
                    pass.place(),
                    Some(Target::Texture(*t)),
                    "it reads what it paints"
                );
            }
            for (b, _) in draw.buffers {
                assert!(seen.buffers.contains_key(b), "a buffer that is gone");
            }
            seen.draws += 1;
        }
        self.inner.draw(draw);
        self.ok("draw");
    }

    fn end(&mut self) {
        if self.is_gone() {
            return;
        }
        assert!(self.pass.take().is_some(), "no pass to end");
        self.inner.end();
        self.ok("end");
    }

    fn copy(&mut self, from: Target, area: IRect, to: Target, at: (i32, i32)) {
        if self.is_gone() {
            return;
        }
        assert!(self.pass.is_none(), "a copy during a pass");
        assert_ne!(from, to);
        assert!(self.room(from).contains(&area), "{area:?}");
        let there = IRect::new(at.0, at.1, area.width() as i32, area.height() as i32);
        assert!(area.is_empty() || self.room(to).contains(&there));
        self.inner.copy(from, area, to, at);
        self.notice(Some(to));
        self.ok("copy");
    }

    fn read(&mut self, from: Target, area: IRect) -> Vec<u32> {
        if self.is_gone() {
            return vec![0; area.width() * area.height()];
        }
        let out = self.inner.read(from, area);
        self.ok("read");
        out
    }

    fn submit(&mut self) {
        if self.is_gone() {
            return;
        }
        if let Some((width, height)) = self.window.take() {
            let all = IRect::new(0, 0, width as i32, height as i32);
            let pixels = self.inner.read(Target::Window(width, height), all);
            self.ok("read of the window");
            self.seen.borrow_mut().shown = Some((width, height, pixels));
        }
        self.inner.submit();
        self.ok("submit");
    }

    fn rest(&mut self) {
        if self.is_gone() {
            return;
        }
        assert!(self.pass.is_none(), "a rest during a pass");
        self.inner.rest();
        self.ok("rest");
    }
}

/// A graphics processor whose every call is checked, and whose textures have at most `limit` pixels on a side.
pub fn checked(limit: u32) -> Option<(Gpu, Rc<RefCell<Seen>>)> {
    let seen = Rc::new(RefCell::new(Seen::default()));
    let gpu = Gpu::offscreen_through(|device| Box::new(Checked::new(device, limit, seen.clone())))
        .inspect_err(|reason| left_out(reason))
        .ok()?;
    Some((gpu, seen))
}
