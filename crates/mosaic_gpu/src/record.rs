//! What a frame consists of, before it is known where everything goes.

use mosaic_paint::{Affine, Blend, Coverage, Fingerprint, IRect, Image, Numbers};

use crate::atlas::Atlas;
use crate::device::{Device, Filter, Format, Mix, Texture, TextureInfo};
use crate::programs::Runner;
use crate::sheet::Place;

/// How a quad computes the part of a pixel that is covered. Numbers are those in `quad.frag`.
pub(crate) mod kind {
    pub const SOLID: u32 = 0;
    /// An upright rectangle with one radius for all corners.
    pub const ROUNDED: u32 = 1;
    /// What is left when a smaller one is taken away.
    pub const RING: u32 = 2;
    /// Any rounded rectangle through any transform.
    pub const GENERAL: u32 = 3;
    pub const GENERAL_RING: u32 = 4;
    /// A mask from the atlas.
    pub const MASK: u32 = 5;
    /// A blurred box.
    pub const PATCH: u32 = 6;
    /// Everything but a blurred box.
    pub const AROUND_PATCH: u32 = 7;
}

/// Where a quad's colors come from.
pub(crate) mod ink {
    pub const GRADIENT: u32 = 1 << 4;
    pub const ATLAS: u32 = 2 << 4;
    pub const EXTRA: u32 = 3 << 4;
}

/// Added to the page of a color that is in the atlas for hard pixels.
pub(crate) const HARD: u16 = 1 << 15;

/// A rectangle of pixels, as the device gets it.
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(C)]
pub(crate) struct Quad {
    pub area: [i16; 4],
    pub shape: [f32; 4],
    pub more: [f32; 2],
    /// Premultiplied, or how much of the ink is left.
    pub color: u32,
    pub refs: [u32; 3],
}

impl Quad {
    pub fn area(&self) -> IRect {
        let [left, top, right, bottom] = self.area.map(i32::from);
        IRect {
            left,
            top,
            right,
            bottom,
        }
    }
}

/// Types that are nothing but numbers.
///
/// # Safety
/// There must be no gaps between fields.
pub(crate) unsafe trait Plain: Copy + PartialEq {}

// SAFETY: 8, 16, 8, 4 and 12 bytes, none of which needs an alignment of more than 4.
unsafe impl Plain for Quad {}
// SAFETY: an array of numbers.
unsafe impl Plain for [f32; 4] {}

/// The bytes of some values.
pub(crate) fn bytes<T: Plain>(values: &[T]) -> &[u8] {
    // SAFETY: there are no gaps, so all bytes are initialized, and any address is aligned for bytes.
    unsafe { std::slice::from_raw_parts(values.as_ptr().cast(), size_of_val(values)) }
}

/// A texture that isn't an atlas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Extra {
    #[default]
    None,
    /// A large picture, by its number in [`Pictures`].
    Picture(u32),
    /// Another layer.
    Layer(u32),
    /// One that the program has made.
    Texture(Texture),
    /// What was behind something, blurred: a layer, and one of its captures.
    Behind(u32, u32),
    /// What a shader of the program painted, by its number in [`Programs`](crate::programs::Programs).
    Run(u32),
}

/// The textures that quads need: pages of an atlas plus 1, or 0 if there is no need for it. That of a color can have [`HARD`] added.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Uses {
    pub mask: u16,
    pub color: u16,
    pub clip: u16,
    pub extra: Extra,
}

impl Uses {
    /// Everything that both need, if that is possible.
    fn join(self, o: Self) -> Option<Self> {
        let page = |a: u16, b: u16| (a == b || a == 0 || b == 0).then_some(a.max(b));
        let extra = match (self.extra, o.extra) {
            (Extra::None, e) | (e, Extra::None) => e,
            (a, b) if a == b => a,
            _ => return None,
        };
        Some(Self {
            mask: page(self.mask, o.mask)?,
            color: page(self.color, o.color)?,
            clip: page(self.clip, o.clip)?,
            extra,
        })
    }
}

/// How quads combine with what is there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Combine {
    Fixed(Mix),
    /// With a copy of what is there, in the shader. The captures to take it from.
    Behind(u32),
}

/// Quads that are drawn at once.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Batch {
    pub first: u32,
    pub count: u32,
    pub uses: Uses,
    pub combine: Combine,
    pub bounds: IRect,
}

/// Something that needs the pixels painted so far.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Capture {
    pub area: IRect,
    /// Not blurred if 0.
    pub sigma: f32,
    /// Where the shader finds out about it.
    pub record: u32,
    /// The copy.
    pub place: Place,
    /// Number of its blur.
    pub blur: Option<u32>,
    /// The effect that looks at it.
    pub run: Option<u32>,
}

/// A point between batches where painting has to stop to copy pixels.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cut {
    pub batch: u32,
    /// The first quad after it.
    quad: u32,
    /// First of the captures; they end with those of the next cut.
    pub capture: u32,
}

/// A rounded or other clip that isn't just a rectangle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct MaskClip {
    pub key: u64,
    /// The pixels of the picture that the mask is for.
    pub area: IRect,
    pub page: u16,
    pub at: (i32, i32),
}

/// What may be painted on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clip {
    pub bounds: IRect,
    /// What `bounds` would be if all shapes covered their whole rectangle.
    pub outer: IRect,
    /// What `outer` would be if all of the picture was painted.
    pub whole: IRect,
    /// Where no shape has an influence.
    pub solid: IRect,
    /// The first record of a shape that isn't a mask.
    pub shapes: u32,
    /// How many of them there are.
    pub count: u32,
    pub mask: Option<MaskClip>,
    /// The first record of all.
    pub first: u32,
}

/// Larger than any picture.
const EVERYWHERE: IRect = IRect {
    left: i32::MIN,
    top: i32::MIN,
    right: i32::MAX,
    bottom: i32::MAX,
};

impl Clip {
    pub const fn rect(bounds: IRect) -> Self {
        Self {
            bounds,
            outer: bounds,
            whole: bounds,
            solid: EVERYWHERE,
            shapes: 0,
            count: 0,
            mask: None,
            first: 0,
        }
    }

    pub fn intersect_rect(&mut self, r: &IRect) {
        self.bounds = self.bounds.intersect(r);
        self.outer = self.outer.intersect(r);
        self.whole = self.whole.intersect(r);
    }

    /// The record that something within `area` needs, and its page.
    pub fn at(&self, area: &IRect) -> (u32, u16) {
        if self.first == 0 || self.solid.contains(area) {
            return (0, 0);
        }
        (self.first, self.mask.map_or(0, |m| m.page + 1))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct State {
    pub m: Affine,
    pub clip: Clip,
}

impl State {
    pub const fn new(bounds: IRect) -> Self {
        Self {
            m: Affine::IDENTITY,
            clip: Clip::rect(bounds),
        }
    }
}

/// Quads that are painted on the same surface. The first layer is the picture itself.
pub(crate) struct Layer {
    pub quads: Vec<Quad>,
    pub batches: Vec<Batch>,
    pub captures: Vec<Capture>,
    pub cuts: Vec<Cut>,
    /// Everything that may be painted on it.
    pub bounds: IRect,
    pub touched: IRect,
    pub depth: u32,
    pub opacity: u8,
    pub blend: Blend,
    /// In pixels.
    pub sigma: f32,
    /// Whether it is painted at all.
    pub used: bool,
    /// Where the shader finds out about it.
    pub record: u32,
    /// Where its pixels, those that are touched, go.
    pub place: Place,
    /// Number of its blur.
    pub blur: Option<u32>,
    /// Number of its first quad among all.
    pub first: u32,
    /// The state to go back to.
    pub outer: State,
    /// Number of saved states when it started.
    pub saved: usize,
}

impl Layer {
    pub fn new() -> Self {
        Self {
            quads: Vec::new(),
            batches: Vec::new(),
            captures: Vec::new(),
            cuts: Vec::new(),
            bounds: IRect::EMPTY,
            touched: IRect::EMPTY,
            depth: 0,
            opacity: 255,
            blend: Blend::Normal,
            sigma: 0.0,
            used: false,
            record: 0,
            place: Place::default(),
            blur: None,
            first: 0,
            outer: State::new(IRect::EMPTY),
            saved: 0,
        }
    }

    /// Forgets everything painted.
    pub fn clear(&mut self) {
        self.quads.clear();
        self.batches.clear();
        self.captures.clear();
        self.cuts.clear();
        self.touched = IRect::EMPTY;
        self.used = false;
        self.blur = None;
        self.sigma = 0.0;
    }

    /// Adds a quad.
    pub fn push(&mut self, quad: Quad, uses: Uses, combine: Combine) {
        self.quads.push(quad);
        self.join(self.quads.len() - 1, uses, combine, &quad.area());
    }

    /// Adds the quads from `first` on, which are inside `area`, to the last batch, or to a new one.
    pub fn join(&mut self, first: usize, uses: Uses, combine: Combine, area: &IRect) {
        let count = (self.quads.len() - first) as u32;
        if count == 0 {
            return;
        }
        self.touched = self.touched.union(area);
        let first = first as u32;
        let fresh = self.cuts.last().is_some_and(|c| c.quad == first);
        if let Some(last) = self.batches.last_mut()
            && !fresh
            && last.combine == combine
            && let Some(uses) = last.uses.join(uses)
        {
            last.uses = uses;
            last.count += count;
            last.bounds = last.bounds.union(area);
            return;
        }
        self.batches.push(Batch {
            first,
            count,
            uses,
            combine,
            bounds: *area,
        });
    }

    /// Makes sure that everything painted so far inside `area` can be copied before what follows. Returns the capture's
    /// number.
    pub fn capture(&mut self, area: IRect, sigma: f32, record: u32) -> u32 {
        // If nothing has been painted there since the last time, it can be done together with that.
        let ready = self.cuts.last().is_some_and(|c| {
            let since = &self.quads[c.quad as usize..];
            since.len() < 1000 && since.iter().all(|q| q.area().intersect(&area).is_empty())
        });
        if !ready {
            self.cuts.push(Cut {
                batch: self.batches.len() as u32,
                quad: self.quads.len() as u32,
                capture: self.captures.len() as u32,
            });
        }
        self.captures.push(Capture {
            area,
            sigma,
            record,
            place: Place::default(),
            blur: None,
            run: None,
        });
        self.captures.len() as u32 - 1
    }

    /// Whether no pixel is painted twice, as far as that is cheap to find out.
    pub fn is_flat(&self) -> bool {
        let quads = &self.quads[..];
        quads.len() <= 64
            && quads.iter().enumerate().all(|(i, a)| {
                let a = a.area();
                quads[..i].iter().all(|b| b.area().intersect(&a).is_empty())
            })
    }
}

/// A picture with a texture of its own.
struct Picture {
    key: u64,
    texture: Texture,
    bytes: usize,
    used: u64,
    /// Which of those that come after each other it has.
    version: u64,
}

/// Pictures that are too large for the atlas.
#[derive(Default)]
pub(crate) struct Pictures {
    all: Vec<Option<Picture>>,
    now: u64,
    pub sent: usize,
    /// Which have gone to save memory, and when.
    gone: Vec<(u64, u64)>,
    /// How often `SPARE_PICTURES` is doubled, and when that was last of use.
    more: (u32, u64),
}

/// Bytes of pictures that weren't used recently.
const SPARE_PICTURES: usize = 64 << 20;
/// Nothing is kept for more frames than this without being used.
const FORGET_PICTURES: u64 = 1000;
/// If a picture is needed again after fewer frames than this, more memory is spent.
const SOON: u64 = 120;
/// How often the memory for them may be doubled.
const MOST_DOUBLINGS: u32 = 3;

impl Pictures {
    /// Finds a part of a picture, or sends it to the device.
    pub fn get(
        &mut self,
        image: &Image,
        part: &IRect,
        filter: Filter,
        device: &mut dyn Device,
    ) -> u32 {
        let all = image.pixmap().bounds();
        let version = image.id();
        let mut key = version;
        if let Some(number) = image.live_number() {
            // Its size tells the smaller versions apart.
            let mut live = Fingerprint::new(number);
            live.add(all.width() as u64);
            live.add(all.height() as u64);
            key = live.value();
        }
        if filter == Filter::Nearest {
            let mut hard = Fingerprint::new(key);
            hard.add(1);
            key = hard.value();
        }
        if *part != all {
            let mut parts = Fingerprint::new(key);
            parts.add(u64::from(part.left as u32) << 32 | u64::from(part.top as u32));
            parts.add(u64::from(part.right as u32) << 32 | u64::from(part.bottom as u32));
            key = parts.value();
        }
        let known = self.find(key);
        if let Some(i) = known
            && self.version(i) == Some(version)
        {
            return i;
        }
        let (width, height) = (part.width(), part.height());
        let row = all.width() * 4;
        let rows = &image.pixmap().bytes()[part.top as usize * row..][..height * row];
        let gathered: Vec<u8>;
        let pixels = if width == all.width() {
            rows
        } else {
            let rows = rows.chunks_exact(row);
            let cut = rows.map(|r| &r[part.left as usize * 4..][..width * 4]);
            gathered = cut.collect::<Vec<_>>().concat();
            &gathered
        };
        if let Some(i) = known
            && let Some(old) = &mut self.all[i as usize]
        {
            // The next one of a video has the place of the one before.
            old.version = version;
            let area = IRect::new(0, 0, width as i32, height as i32);
            device.write_texture(old.texture, 0, area, pixels);
            self.sent += pixels.len();
            return i;
        }
        let info = TextureInfo {
            filter,
            ..TextureInfo::new(width as u32, height as u32, Format::Rgba8)
        };
        let i = self.add(key, &info, pixels, device);
        if let Some(new) = &mut self.all[i as usize] {
            new.version = version;
        }
        i
    }

    fn version(&self, i: u32) -> Option<u64> {
        Some(self.all.get(i as usize)?.as_ref()?.version)
    }

    /// The same for a picture with numbers, of which four are in a texel.
    pub fn numbers(&mut self, numbers: &Numbers, device: &mut dyn Device) -> u32 {
        if let Some(i) = self.find(numbers.id()) {
            return i;
        }
        let width = numbers.width().div_ceil(4);
        let row = width as usize * 16;
        let mut bytes = Vec::with_capacity(row * numbers.height() as usize);
        for (y, values) in numbers
            .values()
            .chunks(numbers.width() as usize)
            .enumerate()
        {
            bytes.extend(values.iter().flat_map(|v| v.to_ne_bytes()));
            bytes.resize((y + 1) * row, 0);
        }
        let info = TextureInfo {
            filter: Filter::Nearest,
            ..TextureInfo::new(width, numbers.height(), Format::Rgba32f)
        };
        self.add(numbers.id(), &info, &bytes, device)
    }

    /// Something for a picture that isn't there.
    pub fn nothing(&mut self, device: &mut dyn Device) -> u32 {
        // No picture has this key.
        if let Some(i) = self.find(0) {
            return i;
        }
        self.add(0, &TextureInfo::new(1, 1, Format::Rgba8), &[0; 4], device)
    }

    fn find(&mut self, key: u64) -> Option<u32> {
        let found = self.all.iter_mut().enumerate().find_map(|(i, p)| {
            let p = p.as_mut().filter(|p| p.key == key)?;
            Some((i, std::mem::replace(&mut p.used, self.now)))
        });
        if let Some((i, used)) = found {
            if used + 1 < self.now {
                // It was good that it was kept.
                self.more.1 = self.now;
            }
            return Some(i as u32);
        }
        // Otherwise two windows with large pictures, or two parts of one, would send theirs in every frame.
        if let Some(i) = self.gone.iter().position(|g| g.0 == key) {
            let (_, when) = self.gone.swap_remove(i);
            if self.now - when < SOON {
                self.more = ((self.more.0 + 1).min(MOST_DOUBLINGS), self.now);
            }
        }
        None
    }

    fn add(&mut self, key: u64, info: &TextureInfo, pixels: &[u8], device: &mut dyn Device) -> u32 {
        let texture = device.texture(info);
        let area = IRect::new(0, 0, info.width as i32, info.height as i32);
        device.write_texture(texture, 0, area, pixels);
        self.sent += pixels.len();
        let picture = Some(Picture {
            key,
            texture,
            bytes: pixels.len(),
            used: self.now,
            version: 0,
        });
        if let Some(i) = self.all.iter().position(Option::is_none) {
            self.all[i] = picture;
            return i as u32;
        }
        self.all.push(picture);
        self.all.len() as u32 - 1
    }

    pub fn texture(&self, i: u32) -> Option<Texture> {
        Some(self.all.get(i as usize)?.as_ref()?.texture)
    }

    /// Ends a frame. Pictures that weren't used for long go, and others too if they take much memory.
    pub fn next(&mut self, device: &mut dyn Device) {
        let now = self.now;
        if now - self.more.1 >= FORGET_PICTURES {
            self.more = (0, now);
        }
        let spare = SPARE_PICTURES << self.more.0;
        self.gone.retain(|g| now - g.1 < SOON);
        loop {
            let unused = self.all.iter_mut().filter_map(|p| {
                let idle = now - p.as_ref()?.used;
                (idle > 0).then_some((idle, p))
            });
            let (mut bytes, mut oldest) = (0, None::<(u64, &mut Option<Picture>)>);
            for (idle, p) in unused {
                bytes += p.as_ref().map_or(0, |p| p.bytes);
                if oldest.as_ref().is_none_or(|o| idle > o.0) {
                    oldest = Some((idle, p));
                }
            }
            let Some((idle, oldest)) = oldest else { break };
            if idle < FORGET_PICTURES && bytes <= spare {
                break;
            }
            if let Some(p) = oldest.take() {
                device.free_texture(p.texture);
                self.gone.push((p.key, now));
            }
        }
        self.now += 1;
        self.sent = 0;
    }

    pub fn clear(&mut self, device: &mut dyn Device) {
        for p in self.all.drain(..).flatten() {
            device.free_texture(p.texture);
        }
        self.gone = Vec::new();
        self.more.0 = 0;
    }
}

/// Everything that is written while painting, and kept from frame to frame.
pub(crate) struct Recorder {
    pub layers: Vec<Layer>,
    /// How many of them are in use.
    pub used: usize,
    /// Layers that are still open.
    pub open: Vec<u32>,
    pub state: State,
    pub saved: Vec<State>,
    /// Numbers for shaders. The first is never used, so that 0 can stand for nothing.
    pub data: Vec<[f32; 4]>,
    pub masks: Atlas,
    pub colors: Atlas,
    /// Small pictures that are enlarged with hard pixels.
    pub hard: Atlas,
    pub pictures: Pictures,
    /// Shaders of the program, once there was one.
    pub programs: Option<Box<dyn Runner>>,
    pub coverage: Coverage,
    pub scratch: Vec<u8>,
    /// How long that had to be at most since the last frame.
    pub needed: usize,
    pub parts: Vec<IRect>,
    /// What everything that looks at its backdrop covers. If any of its pixels are painted, all must be.
    pub backdrops: Vec<IRect>,
    /// The color of the first quad of the picture, if that covers all of it.
    pub background: Option<u32>,
    pub ramp: mosaic_paint::kernels::Ramp,
    pub limit: u32,
}

impl Recorder {
    /// `limit` is the largest size of a texture.
    pub fn new(limit: u32) -> Self {
        Self {
            layers: Vec::new(),
            used: 0,
            open: Vec::new(),
            state: State::new(IRect::EMPTY),
            saved: Vec::new(),
            data: Vec::new(),
            masks: Atlas::new(Format::R8, limit),
            colors: Atlas::new(Format::Rgba8, limit),
            hard: Atlas::new(Format::Rgba8, limit).hard(),
            pictures: Pictures::default(),
            programs: None,
            coverage: Coverage::new(),
            scratch: Vec::new(),
            needed: 0,
            parts: Vec::new(),
            backdrops: Vec::new(),
            background: None,
            ramp: Default::default(),
            limit,
        }
    }

    /// Starts a new picture, of which only `area` will be painted.
    pub fn begin(&mut self, picture: IRect, area: IRect) {
        self.used = 0;
        self.open.clear();
        self.saved.clear();
        self.data.clear();
        self.data.push([0.0; 4]);
        self.background = None;
        self.backdrops.clear();
        if let Some(programs) = &mut self.programs {
            programs.forget();
        }
        self.state = State::new(area);
        self.state.clip.whole = picture;
        self.open_layer(area);
    }

    /// Leaves nothing to paint.
    pub fn forget(&mut self) {
        self.begin(IRect::EMPTY, IRect::EMPTY);
    }

    /// Like `forget`, and gives back the memory of lists.
    pub fn trim(&mut self) {
        self.layers = Vec::new();
        self.data = Vec::new();
        self.saved = Vec::new();
        self.scratch = Vec::new();
        self.backdrops = Vec::new();
        self.forget();
    }

    /// Uses another layer, which is empty.
    pub fn open_layer(&mut self, bounds: IRect) -> &mut Layer {
        let i = self.used;
        self.used += 1;
        if self.layers.len() < self.used {
            self.layers.push(Layer::new());
        }
        let depth = self.open.len() as u32;
        self.open.push(i as u32);
        let layer = &mut self.layers[i];
        layer.clear();
        layer.bounds = bounds;
        layer.depth = depth;
        layer
    }

    /// The layer being painted on.
    pub fn top(&mut self) -> &mut Layer {
        let i = self.open.last().copied().unwrap_or_default();
        &mut self.layers[i as usize]
    }

    /// Adds numbers for shaders. Returns the position of the first.
    pub fn add(&mut self, data: &[[f32; 4]]) -> u32 {
        self.data.extend_from_slice(data);
        (self.data.len() - data.len()) as u32
    }
}
