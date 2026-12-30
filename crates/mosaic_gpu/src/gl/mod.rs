//! OpenGL ES 3.0, OpenGL 3.3 and WebGL 2.

mod api;

use std::ffi::{CStr, c_char, c_void};
use std::num::NonZeroU32;
use std::ptr::null;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

use mosaic_paint::IRect;

use crate::device::{
    Attribute, Buffer, BufferKind, Cull, Depth, Device, Draw, Edge, Filter, Format, Info, Load,
    MAX_TEXTURES, MAX_UNIFORMS, Mix, Pass, Pipeline, PipelineInfo, Primitive, Target, Texture,
    TextureInfo,
};
use crate::record::bytes;
use crate::slots::Slots;
use api::{Api, Enum, Int, Name, c};

/// The most attributes that a pipeline has: what every device offers.
const MAX_ATTRIBUTES: usize = 16;

/// A context of OpenGL.
///
/// It has to be the current one on this thread whenever the device is used, and when it is dropped.
pub struct Gl {
    api: Api,
    info: Info,
    /// Whether it is OpenGL ES, and the version.
    embedded: bool,
    /// What the driver needs before each text.
    first: &'static str,
    version: (u32, u32),
    lost: bool,
    /// Whether memory was asked for since errors were read last.
    asked: bool,
    /// The first error that [`Device::check`] hasn't told.
    error: Enum,
    buffers: Slots<GlBuffer>,
    textures: Slots<GlTexture>,
    pipelines: Slots<GlPipeline>,
    /// Holds index buffers while they are filled.
    spare_array: Name,
    state: State,
    #[cfg(not(target_arch = "wasm32"))]
    binaries: Option<api::Binaries>,
    #[cfg(not(target_arch = "wasm32"))]
    programs: Rc<RefCell<Programs>>,
}

/// Programs as the driver has compiled them. Another context can take them instead of compiling the same texts again.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub(crate) struct Programs {
    /// For the texts with this hash, in a format of the driver's own.
    all: Vec<(u64, Enum, Vec<u8>)>,
    /// Whether what is compiled is added.
    pub collects: bool,
    /// How many contexts had to compile.
    #[cfg(test)]
    pub compiled: std::cell::Cell<usize>,
}

#[cfg(all(test, not(any(target_arch = "wasm32", target_vendor = "apple"))))]
impl Programs {
    pub fn len(&self) -> usize {
        self.all.len()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn hash(texts: &[&str]) -> u64 {
    let mut hasher = DefaultHasher::new();
    texts.hash(&mut hasher);
    hasher.finish()
}

/// What the context was last told, so that it isn't told again.
struct State {
    program: Name,
    array: Name,
    textures: [Name; MAX_TEXTURES],
    unit: usize,
    target: Name,
    mix: Option<Mix>,
    depth: Option<Depth>,
    cull: Option<(Cull, bool)>,
    scissor: Option<[Int; 4]>,
    /// Whether windows have been painted on.
    window: bool,
    /// The pass that is going on.
    pass: Option<Pass>,
}

struct GlBuffer {
    name: Name,
    kind: BufferKind,
    size: u32,
}

struct GlTexture {
    /// A renderbuffer if there are several samples.
    name: Name,
    info: TextureInfo,
    /// For painting on it, made when that happens for the first time.
    framebuffer: Name,
    depth: Name,
}

struct GlPipeline {
    program: Name,
    array: Name,
    target: Int,
    uniforms: Int,
    mode: Enum,
    mix: Mix,
    depth: Depth,
    cull: Cull,
    attributes: [Option<GlAttribute>; MAX_ATTRIBUTES],
    /// What the attributes of each layout were last set to.
    bound: Vec<(Name, u32)>,
    /// The last values of uniforms.
    values: [[f32; 4]; MAX_UNIFORMS],
    flipped: [f32; 4],
}

#[derive(Clone, Copy)]
struct GlAttribute {
    layout: u8,
    size: u8,
    kind: Enum,
    whole: bool,
    normalized: bool,
    stride: u32,
    offset: u32,
}

/// A call of a function of OpenGL.
macro_rules! gl {
    ($self:ident.$f:ident($($arg:expr),* $(,)?)) => {
        // SAFETY: whoever made the device promised that its context is current. All names are those of this context,
        // enumerations are from the specification, and pointers, if there are any, are explained at the call.
        unsafe { ($self.api.$f)($($arg),*) }
    };
}

impl Gl {
    /// Uses the current context.
    ///
    /// # Errors
    /// If it is older than OpenGL 3.3 or OpenGL ES 3.0, or misses a function.
    ///
    /// # Safety
    /// `find` must return null or a function of OpenGL by its name, for a context that is current now and whenever the
    /// device is used or dropped. The device remembers what is bound, so whoever else uses that context, such as a second
    /// device, has to bind everything again afterwards.
    #[cfg(not(target_arch = "wasm32"))]
    pub unsafe fn load(find: &mut dyn FnMut(&CStr) -> *const c_void) -> Result<Self, String> {
        // SAFETY: the caller promises the same.
        let api = unsafe { Api::load(find) }?;
        let mut gl = Self::with(api)?;
        // Some drivers have functions that do nothing or worse, so versions and extensions have to tell.
        let newer = |es, desktop| gl.version >= if gl.embedded { es } else { desktop };
        if !newer((3, 0), (4, 3)) {
            gl.api.glInvalidateFramebuffer = None;
        }
        let name = if newer((3, 2), (4, 5)) || !gl.embedded && gl.has("GL_KHR_robustness") {
            Some(c"glGetGraphicsResetStatus")
        } else if gl.has("GL_KHR_robustness") {
            Some(c"glGetGraphicsResetStatusKHR")
        } else if gl.has("GL_EXT_robustness") {
            Some(c"glGetGraphicsResetStatusEXT")
        } else {
            None
        };
        if gl.has("GL_ANGLE_provoking_vertex") {
            let set = find(c"glProvokingVertexANGLE");
            // SAFETY: the function with this name has this type, and null is `None`.
            let set = unsafe {
                std::mem::transmute::<*const c_void, Option<unsafe extern "system" fn(Enum)>>(set)
            };
            if let Some(set) = set {
                // All vertices of a shape have the same numbers. If the first one may provide them, as in Direct3D, there
                // is less to do.
                // SAFETY: the context is current, and this is GL_FIRST_VERTEX_CONVENTION.
                unsafe { set(0x8e4d) };
            }
        }
        let status = name.map_or(null(), &mut *find);
        let gives = newer((3, 0), (4, 1)) || gl.has("GL_ARB_get_program_binary");
        if gives && gl.number(c::NUM_PROGRAM_BINARY_FORMATS) > 0 {
            // SAFETY: the caller promises the same.
            gl.binaries = unsafe { api::Binaries::load(find) };
        }
        // SAFETY: a function with one of these names has this type, and null is `None`.
        gl.api.glGetGraphicsResetStatus = unsafe {
            std::mem::transmute::<*const c_void, Option<unsafe extern "system" fn() -> Enum>>(
                status,
            )
        };
        Ok(gl)
    }

    /// Uses the WebGL 2 context of the page, which `web/gl.js` connects to this module.
    ///
    /// # Errors
    /// If there is none.
    #[cfg(target_arch = "wasm32")]
    pub fn web() -> Result<Self, String> {
        Self::with(Api::imported())
    }

    /// Changes the size of the page's canvas, which is empty then.
    #[cfg(target_arch = "wasm32")]
    pub fn resize(&mut self, width: u32, height: u32) {
        resize_canvas(width, height);
    }

    fn with(api: Api) -> Result<Self, String> {
        let mut gl = Self {
            api,
            info: Info::default(),
            embedded: false,
            first: "",
            version: (0, 0),
            lost: false,
            asked: false,
            error: 0,
            buffers: Slots::new(),
            textures: Slots::new(),
            pipelines: Slots::new(),
            spare_array: 0,
            state: State {
                program: 0,
                array: 0,
                textures: [0; MAX_TEXTURES],
                unit: 0,
                target: 0,
                mix: None,
                depth: None,
                cull: None,
                scissor: None,
                window: false,
                pass: None,
            },
            #[cfg(not(target_arch = "wasm32"))]
            binaries: None,
            #[cfg(not(target_arch = "wasm32"))]
            programs: Rc::default(),
        };
        let version = gl.text(c::VERSION);
        let embedded = version.starts_with("OpenGL ES");
        let mut numbers = version
            .split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse::<u32>().ok());
        let number = (
            numbers.next().unwrap_or_default(),
            numbers.next().unwrap_or_default(),
        );
        if number < if embedded { (3, 0) } else { (3, 3) } {
            return Err(format!("the driver is too old: {version}"));
        }
        (gl.embedded, gl.version) = (embedded, number);
        #[cfg(not(target_arch = "wasm32"))]
        if confuses_copies(&version) {
            gl.first = "#define mo_more 1\n";
        }
        let name = gl.text(c::RENDERER);
        let driver = format!("{}, {version}", gl.text(c::VENDOR));
        gl.info = Info {
            software: is_software(&name),
            // Some have 32768, but nothing here paints further than this.
            max_texture: gl.number(c::MAX_TEXTURE_SIZE).clamp(2048, 16384) as u32,
            float_targets: !embedded || gl.has("GL_EXT_color_buffer_float"),
            max_samples: gl.number(c::MAX_SAMPLES).max(1) as u32,
            window: Format::Rgba8,
            name,
            driver,
        };
        gl!(gl.glGenVertexArrays(1, &raw mut gl.spare_array));
        gl!(gl.glPixelStorei(c::UNPACK_ALIGNMENT, 1));
        gl!(gl.glEnable(c::SCISSOR_TEST));
        gl!(gl.glDisable(c::DITHER));
        // What went wrong before doesn't matter here.
        gl.read_errors();
        (gl.lost, gl.error) = (false, 0);
        Ok(gl)
    }

    fn number(&self, what: Enum) -> Int {
        let mut out = 0;
        gl!(self.glGetIntegerv(what, &raw mut out));
        out
    }

    #[cfg(target_arch = "wasm32")]
    fn text(&self, what: Enum) -> String {
        let mut out = [0; 256];
        // SAFETY: the page writes no more than there is room for.
        let n = unsafe { api::glText(what, out.as_mut_ptr(), out.len()) };
        String::from_utf8_lossy(&out[..n.min(out.len())]).into_owned()
    }

    #[cfg(target_arch = "wasm32")]
    fn has(&self, extension: &str) -> bool {
        // SAFETY: the page only reads the name.
        unsafe { api::glExtension(extension.as_ptr(), extension.len()) != 0 }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn text(&self, what: Enum) -> String {
        owned(gl!(self.glGetString(what)))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn has(&self, extension: &str) -> bool {
        (0..self.number(c::NUM_EXTENSIONS) as u32)
            .any(|i| owned(gl!(self.glGetStringi(c::EXTENSIONS, i))) == extension)
    }

    fn compile(&self, kind: Enum, text: &str) -> Result<Name, String> {
        const COMMON: &str = "precision highp float;precision highp int;precision highp sampler2D;
uniform vec4 target;uniform vec4 u[16];uniform sampler2D t0,t1,t2,t3,t4;
";
        const VERTEX: &str =
            "vec4 place(vec2 p){return vec4(p.x*target.x-1.,target.z*(p.y*target.y-1.),0.,1.);}
";
        const FRAGMENT: &str = "vec2 pixel(){return vec2(gl_FragCoord.x,target.z<0.?target.w-gl_FragCoord.y:gl_FragCoord.y);}
";
        let version = if self.embedded {
            "#version 300 es\n"
        } else {
            "#version 330 core\n"
        };
        let help = if kind == c::VERTEX_SHADER {
            VERTEX
        } else {
            FRAGMENT
        };
        let parts = [version, self.first, COMMON, help, text];
        let texts = parts.map(|p| p.as_ptr().cast::<c_char>());
        let lengths = parts.map(|p| p.len() as Int);
        let shader = gl!(self.glCreateShader(kind));
        // Five pointers to texts, with their lengths, which are copied.
        gl!(self.glShaderSource(shader, 5, texts.as_ptr(), lengths.as_ptr()));
        gl!(self.glCompileShader(shader));
        let mut ok = 0;
        gl!(self.glGetShaderiv(shader, c::COMPILE_STATUS, &raw mut ok));
        if ok != 0 {
            return Ok(shader);
        }
        let mut len = 0;
        gl!(self.glGetShaderiv(shader, c::INFO_LOG_LENGTH, &raw mut len));
        let mut log = vec![0_u8; len.max(0) as usize + 1];
        // Room for `len` bytes with the zero at the end.
        gl!(self.glGetShaderInfoLog(shader, len, &raw mut len, log.as_mut_ptr().cast()));
        log.truncate(len.max(0) as usize);
        gl!(self.glDeleteShader(shader));
        Err(String::from_utf8_lossy(&log).into_owned())
    }

    /// Takes compiled programs from there, and adds new ones if that is wanted.
    #[cfg(not(any(target_arch = "wasm32", target_vendor = "apple")))]
    pub(crate) fn share(&mut self, programs: Rc<RefCell<Programs>>) {
        self.programs = programs;
    }

    /// Makes a program that was compiled before. The driver may refuse it, for example after an update.
    #[cfg(not(target_arch = "wasm32"))]
    fn known(&self, texts: &[&str]) -> Option<Name> {
        let binaries = self.binaries?;
        let programs = self.programs.borrow();
        let wanted = hash(texts);
        let (_, format, data) = programs.all.iter().find(|p| p.0 == wanted)?;
        let program = gl!(self.glCreateProgram());
        let mut ok = 0;
        // SAFETY: the context is current, and the driver reads as many bytes as there are.
        unsafe {
            (binaries.glProgramBinary)(program, *format, data.as_ptr().cast(), data.len() as Int);
        }
        gl!(self.glGetProgramiv(program, c::LINK_STATUS, &raw mut ok));
        if ok != 0 {
            return Some(program);
        }
        gl!(self.glDeleteProgram(program));
        // It isn't a mistake.
        gl!(self.glGetError());
        None
    }

    /// Asks the driver for a program that it has compiled, if somebody wants it.
    #[cfg(not(target_arch = "wasm32"))]
    fn collect(&self, texts: &[&str], program: Name) {
        let mut programs = self.programs.borrow_mut();
        let Some(binaries) = self.binaries.filter(|_| programs.collects) else {
            return;
        };
        let (mut length, mut format) = (0, 0);
        gl!(self.glGetProgramiv(program, c::PROGRAM_BINARY_LENGTH, &raw mut length));
        let mut data = vec![0_u8; length.max(0) as usize];
        if data.is_empty() {
            return;
        }
        // SAFETY: the context is current, and there is room for `length` bytes.
        unsafe {
            (binaries.glGetProgramBinary)(
                program,
                length,
                &raw mut length,
                &raw mut format,
                data.as_mut_ptr().cast(),
            );
        }
        data.truncate(length.max(0) as usize);
        programs.all.push((hash(texts), format, data));
    }

    fn program(&self, texts: [&str; 2]) -> Result<Name, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(program) = self.known(&texts) {
            return Ok(program);
        }
        #[cfg(all(test, not(target_arch = "wasm32")))]
        {
            let programs = self.programs.borrow();
            programs.compiled.set(programs.compiled.get() + 1);
        }
        let vertex = self.compile(c::VERTEX_SHADER, texts[0])?;
        let fragment = self.compile(c::FRAGMENT_SHADER, texts[1]);
        let program = fragment.and_then(|fragment| {
            let program = self.link(vertex, fragment);
            gl!(self.glDeleteShader(fragment));
            program
        });
        gl!(self.glDeleteShader(vertex));
        #[cfg(not(target_arch = "wasm32"))]
        if let Ok(program) = program {
            self.collect(&texts, program);
        }
        program
    }

    fn link(&self, vertex: Name, fragment: Name) -> Result<Name, String> {
        let program = gl!(self.glCreateProgram());
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(binaries) = self.binaries.filter(|_| self.programs.borrow().collects) {
            // SAFETY: the context is current, and the name is new.
            unsafe {
                (binaries.glProgramParameteri)(program, c::PROGRAM_BINARY_RETRIEVABLE_HINT, 1);
            }
        }
        gl!(self.glAttachShader(program, vertex));
        gl!(self.glAttachShader(program, fragment));
        gl!(self.glLinkProgram(program));
        let mut ok = 0;
        gl!(self.glGetProgramiv(program, c::LINK_STATUS, &raw mut ok));
        if ok != 0 {
            return Ok(program);
        }
        let mut len = 0;
        gl!(self.glGetProgramiv(program, c::INFO_LOG_LENGTH, &raw mut len));
        let mut log = vec![0_u8; len.max(0) as usize + 1];
        // Room for `len` bytes with the zero at the end.
        gl!(self.glGetProgramInfoLog(program, len, &raw mut len, log.as_mut_ptr().cast()));
        log.truncate(len.max(0) as usize);
        gl!(self.glDeleteProgram(program));
        Err(String::from_utf8_lossy(&log).into_owned())
    }

    /// Reads all errors, and keeps the first one for [`Device::check`].
    fn read_errors(&mut self) {
        self.asked = false;
        // There may be several, but a lost context never stops to have them.
        for _ in 0..16 {
            let error = gl!(self.glGetError());
            if error == 0 {
                break;
            }
            // From then on nothing is certain, neither what is painted nor what is in textures.
            self.lost |= error == c::OUT_OF_MEMORY;
            if self.error == 0 {
                self.error = error;
            }
        }
    }

    fn use_program(&mut self, program: Name) {
        if self.state.program != program {
            self.state.program = program;
            gl!(self.glUseProgram(program));
        }
    }

    fn use_array(&mut self, array: Name) {
        if self.state.array != array {
            self.state.array = array;
            gl!(self.glBindVertexArray(array));
        }
    }

    fn use_texture(&mut self, unit: usize, texture: Name) {
        if self.state.textures[unit] != texture {
            self.select(unit);
            self.state.textures[unit] = texture;
            gl!(self.glBindTexture(c::TEXTURE_2D, texture));
        }
    }

    fn select(&mut self, unit: usize) {
        if self.state.unit != unit {
            self.state.unit = unit;
            gl!(self.glActiveTexture(c::TEXTURE0 + unit as u32));
        }
    }

    /// Makes a texture the one that changes apply to.
    fn edit(&mut self, texture: Name) {
        // The last unit, because it changes most often anyway.
        self.select(MAX_TEXTURES - 1);
        self.use_texture(MAX_TEXTURES - 1, texture);
    }

    fn use_buffer(&mut self, kind: BufferKind, name: Name) -> Enum {
        if kind == BufferKind::Indices {
            // Vertex arrays remember it, and those of pipelines must not notice.
            self.use_array(self.spare_array);
            gl!(self.glBindBuffer(c::ELEMENT_ARRAY_BUFFER, name));
            return c::ELEMENT_ARRAY_BUFFER;
        }
        gl!(self.glBindBuffer(c::ARRAY_BUFFER, name));
        c::ARRAY_BUFFER
    }

    /// The framebuffer for painting on a target, and its size. Nothing if the texture is gone, because 0 would be the window.
    fn framebuffer(&mut self, target: Target) -> Option<(Name, (u32, u32))> {
        let texture = match target {
            Target::Window(width, height) => {
                self.choose_buffer();
                return Some((0, (width, height)));
            }
            Target::Texture(texture) => texture,
        };
        let t = self.textures.get(texture.0)?;
        let size = (t.info.width, t.info.height);
        if t.framebuffer == 0 {
            let mut framebuffer = 0;
            // SAFETY: as in `gl!`, which can't be used while `t` is borrowed. There is room for one name.
            unsafe { (self.api.glGenFramebuffers)(1, &raw mut framebuffer) };
            t.framebuffer = framebuffer;
            let (name, samples, format) = (t.name, t.info.samples, t.info.format);
            self.state.target = framebuffer;
            gl!(self.glBindFramebuffer(c::DRAW_FRAMEBUFFER, framebuffer));
            let place = if format == Format::Depth {
                c::DEPTH_ATTACHMENT
            } else {
                c::COLOR_ATTACHMENT0
            };
            if samples > 1 {
                gl!(self.glFramebufferRenderbuffer(
                    c::DRAW_FRAMEBUFFER,
                    place,
                    c::RENDERBUFFER,
                    name
                ));
            } else {
                gl!(self.glFramebufferTexture2D(
                    c::DRAW_FRAMEBUFFER,
                    place,
                    c::TEXTURE_2D,
                    name,
                    0
                ));
            }
            if format == Format::Depth {
                // OpenGL 3.3 wants to hear that there are no colors, neither to write nor to read.
                let none = c::NONE;
                // SAFETY: as in `gl!`, with one enumeration to read.
                unsafe { (self.api.glDrawBuffers)(1, &raw const none) };
                gl!(self.glBindFramebuffer(c::READ_FRAMEBUFFER, framebuffer));
                gl!(self.glReadBuffer(c::NONE));
            }
            return Some((framebuffer, size));
        }
        Some((t.framebuffer, size))
    }

    /// Makes sure that painting on a window changes the picture that is shown next.
    ///
    /// OpenGL that isn't ES decides that when a context becomes current for the first time, which ours do without any
    /// window. Then it is nothing, or the picture that is shown already, and stays so with every window.
    fn choose_buffer(&mut self) {
        if self.embedded || std::mem::replace(&mut self.state.window, true) {
            return;
        }
        self.use_framebuffer(0);
        gl!(self.glBindFramebuffer(c::READ_FRAMEBUFFER, 0));
        let back = c::BACK_LEFT;
        // SAFETY: as in `gl!`, with one enumeration to read.
        unsafe { (self.api.glDrawBuffers)(1, &raw const back) };
        gl!(self.glReadBuffer(c::BACK));
    }

    fn use_framebuffer(&mut self, name: Name) {
        if self.state.target != name {
            self.state.target = name;
            gl!(self.glBindFramebuffer(c::DRAW_FRAMEBUFFER, name));
        }
    }

    fn attach_depth(&mut self, target: Texture, depth: Option<Texture>) {
        let depth = depth
            .and_then(|d| self.textures.get(d.0))
            .map_or((0, 1), |d| (d.name, d.info.samples));
        let Some(t) = self.textures.get(target.0) else {
            return;
        };
        if t.depth == depth.0 {
            return;
        }
        t.depth = depth.0;
        let place = c::DEPTH_ATTACHMENT;
        if depth.1 > 1 {
            gl!(self.glFramebufferRenderbuffer(
                c::DRAW_FRAMEBUFFER,
                place,
                c::RENDERBUFFER,
                depth.0
            ));
        } else {
            gl!(self.glFramebufferTexture2D(c::DRAW_FRAMEBUFFER, place, c::TEXTURE_2D, depth.0, 0));
        }
    }

    /// `area` as OpenGL counts it: from the bottom for windows.
    fn flip(target: Target, area: &IRect) -> [Int; 4] {
        let y = match target {
            Target::Window(_, height) => height as i32 - area.bottom,
            Target::Texture(_) => area.top,
        };
        [
            area.left,
            y,
            area.width() as i32,
            area.bottom.saturating_sub(area.top).max(0),
        ]
    }

    fn scissor(&mut self, target: Target, area: &IRect) {
        let r = Self::flip(target, area);
        if self.state.scissor != Some(r) {
            self.state.scissor = Some(r);
            gl!(self.glScissor(r[0], r[1], r[2], r[3]));
        }
    }

    fn set_mix(&mut self, mix: Mix) {
        let before = self.state.mix.replace(mix);
        if before == Some(mix) {
            return;
        }
        // What the new color, the old one and the old opacity are multiplied with.
        let (new, old, old_alpha) = match mix {
            Mix::Replace => {
                gl!(self.glDisable(c::BLEND));
                return;
            }
            Mix::Over => (c::ONE, c::ONE_MINUS_SRC_ALPHA, c::ONE_MINUS_SRC_ALPHA),
            Mix::Plus => (c::ONE, c::ONE, c::ONE),
            Mix::Screen => (c::ONE, c::ONE_MINUS_SRC_COLOR, c::ONE_MINUS_SRC_COLOR),
            Mix::Times => (c::ZERO, c::SRC_COLOR, c::ONE_MINUS_SRC_ALPHA),
        };
        if matches!(before, None | Some(Mix::Replace)) {
            gl!(self.glEnable(c::BLEND));
        }
        gl!(self.glBlendFuncSeparate(new, old, c::ONE, old_alpha));
    }

    fn set_depth(&mut self, depth: Depth) {
        if self.state.depth.replace(depth) == Some(depth) {
            return;
        }
        if depth == Depth::Ignore {
            gl!(self.glDisable(c::DEPTH_TEST));
        } else {
            gl!(self.glEnable(c::DEPTH_TEST));
        }
        gl!(self.glDepthMask(u8::from(depth == Depth::Nearer)));
    }

    fn set_cull(&mut self, cull: Cull, flipped: bool) {
        if self.state.cull.replace((cull, flipped)) == Some((cull, flipped)) {
            return;
        }
        // Shaders can ask for it even if nothing is left out.
        gl!(self.glFrontFace(if flipped { c::CCW } else { c::CW }));
        if cull == Cull::None {
            gl!(self.glDisable(c::CULL_FACE));
            return;
        }
        gl!(self.glEnable(c::CULL_FACE));
        gl!(self.glCullFace(if cull == Cull::Back {
            c::BACK
        } else {
            c::FRONT
        }));
    }
}

/// Changes the size of the page's canvas.
#[cfg(target_arch = "wasm32")]
pub(crate) fn resize_canvas(width: u32, height: u32) {
    // SAFETY: always allowed.
    unsafe { api::glResize(width, height) };
}

/// Copies a text of the driver.
#[cfg(not(target_arch = "wasm32"))]
fn owned(text: *const c_char) -> String {
    if text.is_null() {
        return String::new();
    }
    // SAFETY: OpenGL returns null or texts that end with a zero byte and stay valid.
    unsafe { CStr::from_ptr(text) }
        .to_string_lossy()
        .into_owned()
}

/// Whether the driver is a Mesa that reads a changed list in place of its copy, by its `GL_VERSION`. What `mosaic_shader` writes does something
/// about it if `mo_more` is 1: see `aparts` in its `shape.rs`.
#[cfg(not(target_arch = "wasm32"))]
fn confuses_copies(version: &str) -> bool {
    let Some((_, mesa)) = version.split_once("Mesa ") else {
        return false;
    };
    let mut numbers = mesa.split(|c: char| !c.is_ascii_digit());
    let [a, b, c] = [(); 3].map(|()| numbers.next().and_then(|n| n.parse().ok()).unwrap_or(0));
    ((23, 1, 0)..=(26, 1, 4)).contains(&(a, b, c))
}

/// Whether a renderer of this name does its work on the processor.
fn is_software(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [
        "llvmpipe",
        "softpipe",
        "swrast",
        "swiftshader",
        "software",
        "gdi generic",
        "basic render",
        "lavapipe",
        "openswr",
    ]
    .iter()
    .any(|part| name.contains(part))
}

/// The numbers for a format: how it is stored, its channels, and their type.
fn format(format: Format) -> (Enum, Enum, Enum) {
    match format {
        Format::R8 => (c::R8, c::RED, c::UNSIGNED_BYTE),
        Format::Rgba8 => (c::RGBA8, c::RGBA, c::UNSIGNED_BYTE),
        Format::Rgba16f => (c::RGBA16F, c::RGBA, c::HALF_FLOAT),
        Format::Rgba32f => (c::RGBA32F, c::RGBA, c::FLOAT),
        Format::Depth => (c::DEPTH_COMPONENT24, c::DEPTH_COMPONENT, c::UNSIGNED_INT),
    }
}

/// Bytes per pixel.
fn pixel_size(format: Format) -> usize {
    match format {
        Format::R8 => 1,
        Format::Rgba8 | Format::Depth => 4,
        Format::Rgba16f => 8,
        Format::Rgba32f => 16,
    }
}

/// An offset into the buffer in use, which OpenGL wants as a pointer.
fn offset(bytes: u32) -> *const c_void {
    std::ptr::without_provenance(bytes as usize)
}

impl Device for Gl {
    fn info(&self) -> &Info {
        &self.info
    }

    fn is_lost(&mut self) -> bool {
        // Not each time, because a browser has to wait for another process.
        if self.asked {
            self.read_errors();
        }
        if !self.lost
            && let Some(status) = self.api.glGetGraphicsResetStatus
        {
            // SAFETY: as in `gl!`.
            self.lost = unsafe { status() } != 0;
        }
        self.lost
    }

    fn check(&mut self) -> Option<String> {
        self.read_errors();
        let first = std::mem::take(&mut self.error);
        (first != 0).then(|| format!("OpenGL error {first:#x}"))
    }

    fn buffer(&mut self, kind: BufferKind, size: u32) -> Buffer {
        let mut name = 0;
        gl!(self.glGenBuffers(1, &raw mut name));
        let target = self.use_buffer(kind, name);
        let usage = if kind == BufferKind::Stream {
            c::STREAM_DRAW
        } else {
            c::STATIC_DRAW
        };
        gl!(self.glBufferData(target, size as isize, null(), usage));
        self.asked = true;
        Buffer(self.buffers.add(GlBuffer { name, kind, size }))
    }

    fn write_buffer(&mut self, buffer: Buffer, offset: u32, data: &[u8]) {
        let Some(&mut GlBuffer { name, kind, size }) = self.buffers.get(buffer.0) else {
            return;
        };
        if data.is_empty() || offset as usize + data.len() > size as usize {
            return;
        }
        let target = self.use_buffer(kind, name);
        if kind == BufferKind::Stream && offset == 0 {
            // New memory, because the old one may still be in use.
            gl!(self.glBufferData(target, size as isize, null(), c::STREAM_DRAW));
        }
        // As many bytes as `data` has are read.
        gl!(self.glBufferSubData(
            target,
            offset as isize,
            data.len() as isize,
            data.as_ptr().cast()
        ));
    }

    fn free_buffer(&mut self, buffer: Buffer) {
        if let Some(b) = self.buffers.take(buffer.0) {
            // The vertex array of a pipeline would keep its memory until something else is drawn with it.
            let target = self.use_buffer(b.kind, b.name);
            gl!(self.glBufferData(target, 0, null(), c::STATIC_DRAW));
            gl!(self.glDeleteBuffers(1, &raw const b.name));
            // Another buffer may get the same name.
            for p in self.pipelines.all.iter_mut().flatten() {
                p.bound.fill((0, 0));
            }
        }
    }

    fn texture(&mut self, info: &TextureInfo) -> Texture {
        let (width, height) = (info.width as Int, info.height as Int);
        let (internal, channels, kind) = format(info.format);
        let mut name = 0;
        if info.samples > 1 {
            gl!(self.glGenRenderbuffers(1, &raw mut name));
            gl!(self.glBindRenderbuffer(c::RENDERBUFFER, name));
            gl!(self.glRenderbufferStorageMultisample(
                c::RENDERBUFFER,
                info.samples as Int,
                internal,
                width,
                height
            ));
        } else {
            gl!(self.glGenTextures(1, &raw mut name));
            self.edit(name);
            let (small, large) = match info.filter {
                Filter::Nearest => (c::NEAREST, c::NEAREST),
                Filter::Linear => (c::LINEAR, c::LINEAR),
                Filter::Mipmaps => (c::LINEAR_MIPMAP_LINEAR, c::LINEAR),
            };
            let [across, down] = info.edges.map(|e| match e {
                Edge::Hold => c::CLAMP_TO_EDGE,
                Edge::Repeat => c::REPEAT,
                Edge::Mirror => c::MIRRORED_REPEAT,
            });
            for (what, value) in [
                (c::TEXTURE_MIN_FILTER, small),
                (c::TEXTURE_MAG_FILTER, large),
                (c::TEXTURE_WRAP_S, across),
                (c::TEXTURE_WRAP_T, down),
                (c::TEXTURE_MAX_LEVEL, info.levels.max(1) as Int - 1),
            ] {
                gl!(self.glTexParameteri(c::TEXTURE_2D, what, value));
            }
            for level in 0..info.levels.max(1) {
                gl!(self.glTexImage2D(
                    c::TEXTURE_2D,
                    level as Int,
                    internal as Int,
                    (width >> level).max(1),
                    (height >> level).max(1),
                    0,
                    channels,
                    kind,
                    null()
                ));
            }
        }
        self.asked = true;
        Texture(self.textures.add(GlTexture {
            name,
            info: *info,
            framebuffer: 0,
            depth: 0,
        }))
    }

    fn size(&mut self, texture: Texture) -> Option<(u32, u32)> {
        let info = &self.textures.get(texture.0)?.info;
        Some((info.width, info.height))
    }

    fn write_texture(&mut self, texture: Texture, level: u32, area: IRect, data: &[u8]) {
        let Some(t) = self.textures.get(texture.0) else {
            return;
        };
        let (name, info) = (t.name, t.info);
        let size = area.width() * area.height() * pixel_size(info.format);
        if size == 0 || data.len() < size || info.samples > 1 {
            return;
        }
        self.edit(name);
        let (_, channels, kind) = format(info.format);
        // `data` has all rows, as checked above, without gaps between them.
        gl!(self.glTexSubImage2D(
            c::TEXTURE_2D,
            level as Int,
            area.left,
            area.top,
            area.width() as Int,
            area.height() as Int,
            channels,
            kind,
            data.as_ptr().cast()
        ));
    }

    fn make_mipmaps(&mut self, texture: Texture) {
        if let Some(t) = self.textures.get(texture.0) {
            let name = t.name;
            self.edit(name);
            gl!(self.glGenerateMipmap(c::TEXTURE_2D));
        }
    }

    fn free_texture(&mut self, texture: Texture) {
        let Some(t) = self.textures.take(texture.0) else {
            return;
        };
        if t.framebuffer != 0 {
            gl!(self.glDeleteFramebuffers(1, &raw const t.framebuffer));
            if self.state.target == t.framebuffer {
                self.state.target = 0;
            }
        }
        if t.info.samples > 1 {
            gl!(self.glDeleteRenderbuffers(1, &raw const t.name));
        } else {
            gl!(self.glDeleteTextures(1, &raw const t.name));
            for name in &mut self.state.textures {
                if *name == t.name {
                    *name = 0;
                }
            }
        }
        if t.info.format == Format::Depth {
            // Framebuffers would keep its memory, and take another one with the same name for it.
            let before = self.state.target;
            for i in 0..self.textures.all.len() as u32 {
                let other = Texture(NonZeroU32::MIN.saturating_add(i));
                if let Some(o) = self.textures.get(other.0)
                    && o.depth == t.name
                {
                    let framebuffer = o.framebuffer;
                    self.use_framebuffer(framebuffer);
                    self.attach_depth(other, None);
                }
            }
            self.use_framebuffer(before);
        }
    }

    fn pipeline(&mut self, info: &PipelineInfo) -> Result<Pipeline, String> {
        let count: usize = info.layouts.iter().map(|l| l.attributes.len()).sum();
        if count > MAX_ATTRIBUTES {
            return Err("too many attributes".into());
        }
        let program = self.program(info.shader.glsl)?;
        self.use_program(program);
        let place = |name: &CStr| gl!(self.glGetUniformLocation(program, name.as_ptr()));
        let (target, uniforms) = (place(c"target"), place(c"u"));
        for (unit, name) in [c"t0", c"t1", c"t2", c"t3", c"t4"].into_iter().enumerate() {
            let at = place(name);
            if at >= 0 {
                gl!(self.glUniform1i(at, unit as Int));
            }
        }
        let mut array = 0;
        gl!(self.glGenVertexArrays(1, &raw mut array));
        self.use_array(array);
        let mut attributes = [None; MAX_ATTRIBUTES];
        let mut slots = attributes.iter_mut().enumerate();
        for (i, layout) in info.layouts.iter().enumerate() {
            for &(kind, offset) in layout.attributes {
                let (size, kind, whole, normalized) = match kind {
                    Attribute::Float(n) => (n, c::FLOAT, false, false),
                    Attribute::Short(n) => (n, c::SHORT, false, false),
                    Attribute::Color => (4, c::UNSIGNED_BYTE, false, true),
                    Attribute::Uint(n) => (n, c::UNSIGNED_INT, true, false),
                };
                let Some((index, slot)) = slots.next() else {
                    break;
                };
                *slot = Some(GlAttribute {
                    layout: i as u8,
                    size,
                    kind,
                    whole,
                    normalized,
                    stride: layout.stride,
                    offset,
                });
                gl!(self.glEnableVertexAttribArray(index as u32));
                gl!(self.glVertexAttribDivisor(index as u32, layout.instances.into()));
            }
        }
        Ok(Pipeline(self.pipelines.add(GlPipeline {
            program,
            array,
            target,
            uniforms,
            mode: match info.primitive {
                Primitive::Triangles => c::TRIANGLES,
                Primitive::Strip => c::TRIANGLE_STRIP,
                Primitive::Lines => c::LINES,
            },
            mix: info.mix,
            depth: info.depth,
            cull: info.cull,
            attributes,
            bound: vec![(0, 0); info.layouts.len()],
            // Nobody sends these bits, so the first numbers are always sent.
            values: [[f32::from_bits(u32::MAX); 4]; MAX_UNIFORMS],
            flipped: [0.0; 4],
        })))
    }

    fn free_pipeline(&mut self, pipeline: Pipeline) {
        if let Some(p) = self.pipelines.take(pipeline.0) {
            self.use_program(0);
            self.use_array(0);
            gl!(self.glDeleteProgram(p.program));
            gl!(self.glDeleteVertexArrays(1, &raw const p.array));
        }
    }

    fn begin(&mut self, pass: &Pass) {
        let Some(place) = pass.place() else { return };
        let Some((name, (width, height))) = self.framebuffer(place) else {
            return;
        };
        self.use_framebuffer(name);
        if let Some(Target::Texture(texture)) = pass.target {
            self.attach_depth(texture, pass.depth);
        }
        gl!(self.glViewport(0, 0, width as Int, height as Int));
        self.scissor(place, &pass.area);
        let mut clear = 0;
        match pass.load {
            _ if pass.target.is_none() => {}
            Load::Keep => {}
            Load::Clear([r, g, b, a]) => {
                gl!(self.glClearColor(r, g, b, a));
                clear = c::COLOR_BUFFER_BIT;
            }
            Load::Discard => {
                if let Some(invalidate) = self.api.glInvalidateFramebuffer
                    && pass
                        .area
                        .contains(&IRect::new(0, 0, width as i32, height as i32))
                {
                    let what = if name == 0 {
                        c::COLOR
                    } else {
                        c::COLOR_ATTACHMENT0
                    };
                    // SAFETY: as in `gl!`, with one enumeration to read.
                    unsafe { invalidate(c::DRAW_FRAMEBUFFER, 1, &raw const what) };
                }
            }
        }
        if pass.depth.is_some() {
            self.set_depth(Depth::Nearer);
            clear |= c::DEPTH_BUFFER_BIT;
        }
        if clear != 0 {
            gl!(self.glClear(clear));
        }
        self.state.pass = Some(*pass);
    }

    fn draw(&mut self, draw: &Draw) {
        let Some(pass) = self.state.pass else { return };
        let Some(place) = pass.place() else { return };
        let clip = draw.clip.intersect(&pass.area);
        if clip.is_empty() || draw.count == 0 || draw.instances == 0 {
            return;
        }
        let Some(p) = self.pipelines.get(draw.pipeline.0) else {
            return;
        };
        let (program, array, mode) = (p.program, p.array, p.mode);
        let (mix, depth, cull) = (p.mix, p.depth, p.cull);
        self.use_program(program);
        self.use_array(array);
        self.set_mix(mix);
        self.set_depth(depth);
        let (window, size) = match place {
            Target::Window(width, height) => (true, (width, height)),
            Target::Texture(t) => {
                let info = self.textures.get(t.0).map(|t| t.info);
                (false, info.map_or((1, 1), |i| (i.width, i.height)))
            }
        };
        self.set_cull(cull, window);
        self.scissor(place, &clip);
        for (unit, texture) in draw.textures.iter().take(MAX_TEXTURES).enumerate() {
            if let Some(t) = texture.and_then(|t| self.textures.get(t.0)) {
                let name = t.name;
                self.use_texture(unit, name);
            }
        }
        let Some(p) = self.pipelines.get(draw.pipeline.0) else {
            return;
        };
        let flipped = [
            2.0 / size.0 as f32,
            2.0 / size.1 as f32,
            if window { -1.0 } else { 1.0 },
            size.1 as f32,
        ];
        let api = &self.api;
        if p.flipped != flipped {
            p.flipped = flipped;
            // SAFETY: as in `gl!`, with four numbers to read.
            unsafe { (api.glUniform4fv)(p.target, 1, flipped.as_ptr()) };
        }
        let n = draw.uniforms.len().min(MAX_UNIFORMS);
        // The two zeros are equal, but not for a shader.
        if n > 0 && bytes(&p.values[..n]) != bytes(&draw.uniforms[..n]) {
            p.values[..n].copy_from_slice(&draw.uniforms[..n]);
            // SAFETY: as in `gl!`, with four times `n` numbers to read.
            unsafe { (api.glUniform4fv)(p.uniforms, n as Int, draw.uniforms.as_ptr().cast()) };
        }
        for (i, &(buffer, start)) in draw.buffers.iter().enumerate().take(p.bound.len()) {
            let Some(b) = self.buffers.get(buffer.0) else {
                return;
            };
            if p.bound[i] == (b.name, start) {
                continue;
            }
            p.bound[i] = (b.name, start);
            // SAFETY: as in `gl!`. All pointers are offsets into the buffer.
            unsafe { (api.glBindBuffer)(c::ARRAY_BUFFER, b.name) };
            let own = |a: &GlAttribute| usize::from(a.layout) == i;
            for (index, a) in p.attributes.iter().flatten().enumerate() {
                if !own(a) {
                    continue;
                }
                let (index, size) = (index as u32, a.size.into());
                let (stride, at) = (a.stride as Int, offset(start + a.offset));
                // SAFETY: as above.
                unsafe {
                    if a.whole {
                        (api.glVertexAttribIPointer)(index, size, a.kind, stride, at);
                    } else {
                        (api.glVertexAttribPointer)(
                            index,
                            size,
                            a.kind,
                            a.normalized.into(),
                            stride,
                            at,
                        );
                    }
                }
            }
        }
        let (count, instances) = (draw.count as Int, draw.instances as Int);
        match draw.indices {
            None => gl!(self.glDrawArraysInstanced(mode, 0, count, instances)),
            Some((buffer, start, wide)) => {
                let Some(b) = self.buffers.get(buffer.0) else {
                    return;
                };
                let name = b.name;
                gl!(self.glBindBuffer(c::ELEMENT_ARRAY_BUFFER, name));
                let kind = if wide {
                    c::UNSIGNED_INT
                } else {
                    c::UNSIGNED_SHORT
                };
                gl!(self.glDrawElementsInstanced(mode, count, kind, offset(start), instances));
            }
        }
    }

    fn end(&mut self) {
        let Some(pass) = self.state.pass.take() else {
            return;
        };
        if let (Some(from), Some(to)) = (pass.target, pass.resolve) {
            let origin = (pass.area.left, pass.area.top);
            self.copy(from, pass.area, Target::Texture(to), origin);
        }
    }

    fn copy(&mut self, from: Target, area: IRect, to: Target, at: (i32, i32)) {
        if area.is_empty() {
            return;
        }
        let (Some((source, _)), Some((destination, _))) =
            (self.framebuffer(from), self.framebuffer(to))
        else {
            return;
        };
        self.use_framebuffer(destination);
        let target = IRect::new(at.0, at.1, area.width() as i32, area.height() as i32);
        self.scissor(to, &target);
        let ([sx, mut sy, width, height], [dx, dy, ..]) =
            (Self::flip(from, &area), Self::flip(to, &target));
        let mut end = sy + height;
        if matches!(from, Target::Window(..)) != matches!(to, Target::Window(..)) {
            std::mem::swap(&mut sy, &mut end);
        }
        gl!(self.glBindFramebuffer(c::READ_FRAMEBUFFER, source));
        gl!(self.glBlitFramebuffer(
            sx,
            sy,
            sx + width,
            end,
            dx,
            dy,
            dx + width,
            dy + height,
            c::COLOR_BUFFER_BIT,
            c::NEAREST as Enum
        ));
    }

    fn read(&mut self, from: Target, area: IRect) -> Vec<u32> {
        let mut out = vec![0; area.width() * area.height()];
        let Some((source, _)) = self.framebuffer(from) else {
            return out;
        };
        gl!(self.glBindFramebuffer(c::READ_FRAMEBUFFER, source));
        let [x, y, width, height] = Self::flip(from, &area);
        // Four bytes for each pixel, which is what `out` has room for.
        gl!(self.glReadPixels(
            x,
            y,
            width,
            height,
            c::RGBA,
            c::UNSIGNED_BYTE,
            out.as_mut_ptr().cast()
        ));
        if matches!(from, Target::Window(..)) {
            let width = area.width();
            for y in 0..area.height() / 2 {
                let (upper, lower) = out.split_at_mut((area.height() - 1 - y) * width);
                upper[y * width..][..width].swap_with_slice(&mut lower[..width]);
            }
        }
        out
    }

    fn submit(&mut self) {
        gl!(self.glFlush());
    }
}

impl Drop for Gl {
    fn drop(&mut self) {
        // Contexts may be shared or go on being used, so nothing is left behind.
        for i in 0..self.pipelines.all.len() as u32 {
            self.free_pipeline(Pipeline(NonZeroU32::MIN.saturating_add(i)));
        }
        for i in 0..self.textures.all.len() as u32 {
            self.free_texture(Texture(NonZeroU32::MIN.saturating_add(i)));
        }
        for i in 0..self.buffers.all.len() as u32 {
            self.free_buffer(Buffer(NonZeroU32::MIN.saturating_add(i)));
        }
        gl!(self.glDeleteVertexArrays(1, &raw const self.spare_array));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_is_recognized() {
        for name in [
            "llvmpipe (LLVM 20.1.2, 256 bits)",
            "softpipe",
            "Google SwiftShader",
            "ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device (Subzero) (0x0000C0DE)), SwiftShader driver)",
            "ANGLE (Microsoft, Microsoft Basic Render Driver Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "GDI Generic",
            "Apple Software Renderer",
        ] {
            assert!(is_software(name), "{name}");
        }
        for name in [
            "Mesa Intel(R) UHD Graphics 620 (KBL GT2)",
            "NVIDIA GeForce RTX 3080/PCIe/SSE2",
            "Mali-G78",
            "ANGLE (AMD, AMD Radeon(TM) Graphics Direct3D11 vs_5_0 ps_5_0, D3D11)",
            "zink Vulkan 1.3(NVIDIA)",
        ] {
            assert!(!is_software(name), "{name}");
        }
    }

    #[test]
    fn some_versions_confuse_copies() {
        for version in [
            "4.6 (Core Profile) Mesa 23.1.0",
            "OpenGL ES 3.2 Mesa 23.2.1-1ubuntu3.1~22.04.4",
            "OpenGL ES 3.2 Mesa 25.2.8-0ubuntu0.24.04.5",
            "4.6 (Compatibility Profile) Mesa 24.2.0-devel (git-7d6b4b1c3a)",
            "4.6 (Core Profile) Mesa 26.1.4",
        ] {
            assert!(confuses_copies(version), "{version}");
        }
        for version in [
            "3.3 (Core Profile) Mesa 23.0.4",
            "4.6 (Core Profile) Mesa 26.1.5",
            "OpenGL ES 3.2 Mesa 26.2.4-1ubuntu1~26.04.1",
            "4.6.0 NVIDIA 580.159.04",
            "OpenGL ES 3.2 V@0615.80",
            "WebGL 2.0 (OpenGL ES 3.0 Chromium)",
            "Mesa",
            "",
        ] {
            assert!(!confuses_copies(version), "{version}");
        }
    }
}
