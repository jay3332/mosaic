//! OpenGL from 4.3 on and OpenGL ES from 3.1 on, which have compute shaders.
//!
//! The context comes from outside, for example from `mosaic_gpu`. It may be used for other things between two calls, so nothing is expected to
//! be bound here, and what is bound stays so.

use std::ffi::{CStr, CString, c_char, c_void};
use std::ptr::null;
use std::rc::Rc;

use crate::card::{Answer, Buffer, Card, Program, Run, Slots, Ticket, Trouble};
use crate::{Shader, clock};

type Enum = u32;
type Int = i32;
type Name = u32;
type Sync = *const c_void;

/// Declares a table of functions, and how to fill it by their names.
macro_rules! functions {
    ($table:ident: $($name:ident($($t:ty),*) $(-> $r:ty)?;)*) => {
        #[allow(non_snake_case)]
        struct $table { $($name: unsafe extern "system" fn($($t),*) $(-> $r)?,)* }

        impl $table {
            /// # Safety
            /// `find` must return null, or the function of OpenGL with that name, which must stay valid.
            unsafe fn load(find: &mut dyn FnMut(&CStr) -> *const c_void) -> Result<Self, String> {
                Ok(Self { $($name: {
                    const NAME: &CStr = match CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()) {
                        Ok(name) => name,
                        Err(_) => c"",
                    };
                    let found = find(NAME);
                    if found.is_null() {
                        return Err(concat!(stringify!($name), " is missing").into());
                    }
                    // SAFETY: the function has this name, and so this type in the C headers.
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "system" fn($($t),*) $(-> $r)?>(found) }
                },)* })
            }
        }
    };
}

functions! {
    Functions:
    glAttachShader(Name, Name);
    glBindBuffer(Enum, Name);
    glBindBufferBase(Enum, u32, Name);
    glBufferData(Enum, isize, *const c_void, Enum);
    glBufferSubData(Enum, isize, isize, *const c_void);
    glClientWaitSync(Sync, u32, u64) -> Enum;
    glCompileShader(Name);
    glCreateProgram() -> Name;
    glCreateShader(Enum) -> Name;
    glDeleteBuffers(Int, *const Name);
    glDeleteProgram(Name);
    glDeleteShader(Name);
    glDeleteSync(Sync);
    glDispatchCompute(u32, u32, u32);
    glFenceSync(Enum, u32) -> Sync;
    glFlush();
    glGenBuffers(Int, *mut Name);
    glGetError() -> Enum;
    glGetIntegerv(Enum, *mut Int);
    glGetProgramInfoLog(Name, Int, *mut Int, *mut c_char);
    glGetProgramiv(Name, Enum, *mut Int);
    glGetShaderInfoLog(Name, Int, *mut Int, *mut c_char);
    glGetShaderiv(Name, Enum, *mut Int);
    glGetString(Enum) -> *const c_char;
    glGetUniformLocation(Name, *const c_char) -> Int;
    glLinkProgram(Name);
    glMapBufferRange(Enum, isize, isize, u32) -> *const c_void;
    glMemoryBarrier(u32);
    glShaderSource(Name, Int, *const *const c_char, *const Int);
    glUniform4uiv(Int, Int, *const u32);
    glUnmapBuffer(Enum) -> u8;
    glUseProgram(Name);
}

functions! {
    // In OpenGL ES these belong to an extension, and their names end with `EXT`.
    Marks:
    glDeleteQueries(Int, *const Name);
    glGenQueries(Int, *mut Name);
    glGetQueryiv(Enum, Enum, *mut Int);
    glGetQueryObjectui64v(Name, Enum, *mut u64);
    glGetQueryObjectuiv(Name, Enum, *mut u32);
    glQueryCounter(Name, Enum);
}

type ResetStatus = unsafe extern "system" fn() -> Enum;

// Numbers from the C headers.
const OUT_OF_MEMORY: Enum = 0x0505;
const CONTEXT_LOST: Enum = 0x0507;
const RENDERER: Enum = 0x1f01;
const VERSION: Enum = 0x1f02;
const EXTENSIONS: Enum = 0x1f03;
const QUERY_COUNTER_BITS: Enum = 0x8864;
const QUERY_RESULT: Enum = 0x8866;
const QUERY_RESULT_AVAILABLE: Enum = 0x8867;
const TIMESTAMP: Enum = 0x8e28;
const GPU_DISJOINT_EXT: Enum = 0x8fbb;
const COPY_READ_BUFFER: Enum = 0x8f36;
const COPY_READ_BUFFER_BINDING: Enum = 0x8f36;
const STREAM_COPY: Enum = 0x88e2;
const COMPUTE_SHADER: Enum = 0x91b9;
const COMPILE_STATUS: Enum = 0x8b81;
const LINK_STATUS: Enum = 0x8b82;
const CURRENT_PROGRAM: Enum = 0x8b8d;
const SHADER_STORAGE_BUFFER: Enum = 0x90d2;
const MAX_COMPUTE_SHADER_STORAGE_BLOCKS: Enum = 0x90db;
const MAX_SHADER_STORAGE_BLOCK_SIZE: Enum = 0x90de;
const MAP_READ_BIT: u32 = 1;
const BUFFER_UPDATE_BARRIER_BIT: u32 = 0x0200;
const SHADER_STORAGE_BARRIER_BIT: u32 = 0x2000;
const SYNC_GPU_COMMANDS_COMPLETE: Enum = 0x9117;
const TIMEOUT_EXPIRED: Enum = 0x911b;
const WAIT_FAILED: Enum = 0x911d;
const SYNC_FLUSH_COMMANDS_BIT: u32 = 1;

/// How many items start together: what the shaders say.
const GROUP: usize = 64;

/// How to use a context.
pub(crate) struct Context {
    /// Makes it current. `false` if it is gone.
    pub enter: Box<dyn FnMut() -> bool>,
    /// Finds a function by its name, or returns null.
    pub find: Box<dyn FnMut(&CStr) -> *const c_void>,
}

struct Memory {
    name: Name,
    /// In words.
    size: usize,
}

struct Kernel {
    name: Name,
    numbers: Int,
}

/// What every run needs for itself.
#[derive(Clone, Copy)]
struct Extra {
    /// The buffer with the least position that stopped.
    least: Name,
    /// The marks for its beginning and its end, if there is a clock.
    marks: [Name; 2],
}

struct Work {
    done: Sync,
    /// Also the buffer with the results, which have so many words, and how often the clock had stumbled.
    run: Option<(Extra, Name, usize, u32)>,
    /// What is read.
    read: Option<Buffer>,
}

/// The clock of a card, for marks between commands. Nobody waits for it, and it can be used while somebody else measures something with
/// `GL_TIME_ELAPSED`, which is possible only once at a time.
struct Clock {
    gl: Marks,
    /// The bits that it has.
    mask: u64,
    is_es: bool,
    /// How often times were wrong, for example because the card changed its speed. Only OpenGL ES says so.
    stumbles: u32,
}

impl Clock {
    /// The clock of a context, if it has one.
    ///
    /// # Safety
    /// `find` must give functions of the context, which is current, or null.
    unsafe fn new(
        gl: &Functions,
        is_es: bool,
        find: &mut dyn FnMut(&CStr) -> *const c_void,
    ) -> Option<Self> {
        // SAFETY: gives null or a text that ends with a zero byte. Without the extension the functions aren't used.
        unsafe {
            if is_es {
                let all = (gl.glGetString)(EXTENSIONS);
                let wanted = b"GL_EXT_disjoint_timer_query";
                if all.is_null()
                    || !CStr::from_ptr(all)
                        .to_bytes()
                        .split(|byte| *byte == b' ')
                        .any(|name| name == wanted)
                {
                    return None;
                }
            }
            let gl = Marks::load(&mut |name| {
                let end: &[u8] = if is_es { b"EXT" } else { b"" };
                let name = CString::new([name.to_bytes(), end].concat());
                name.map_or(null(), |name| find(&name))
            });
            let gl = gl.ok()?;
            let mut bits = 0;
            (gl.glGetQueryiv)(TIMESTAMP, QUERY_COUNTER_BITS, &raw mut bits);
            let mask = match bits {
                64.. => u64::MAX,
                1.. => (1 << bits) - 1,
                _ => return None,
            };
            Some(Self {
                gl,
                mask,
                is_es,
                stumbles: 0,
            })
        }
    }

    fn free(&self, marks: [Name; 2]) {
        // SAFETY: names that `marks` gave.
        unsafe { (self.gl.glDeleteQueries)(2, marks.as_ptr()) };
    }

    fn marks(&self) -> [Name; 2] {
        let mut marks = [0; 2];
        // SAFETY: there is room for two names.
        unsafe { (self.gl.glGenQueries)(2, marks.as_mut_ptr()) };
        marks
    }

    /// Remembers when all commands until now are done.
    fn mark(&self, mark: Name) {
        // SAFETY: a name that `marks` gave.
        unsafe { (self.gl.glQueryCounter)(mark, TIMESTAMP) };
    }

    /// The nanoseconds between two marks, if they are known already and right. Before the first one, there were so many stumbles.
    fn between(&mut self, gl: &Functions, [first, last]: [Name; 2], stumbles: u32) -> Option<f64> {
        let (mut stumbled, mut is_known, mut times) = (0, 0, [0; 2]);
        // SAFETY: names that `marks` gave, and room for each number.
        unsafe {
            if self.is_es {
                // This also forgets it.
                (gl.glGetIntegerv)(GPU_DISJOINT_EXT, &raw mut stumbled);
                self.stumbles += u32::from(stumbled != 0);
            }
            (self.gl.glGetQueryObjectuiv)(last, QUERY_RESULT_AVAILABLE, &raw mut is_known);
            if is_known == 0 || stumbles != self.stumbles {
                return None;
            }
            for (mark, time) in [first, last].into_iter().zip(&mut times) {
                (self.gl.glGetQueryObjectui64v)(mark, QUERY_RESULT, time);
            }
        }
        let time = times[1].wrapping_sub(times[0]) & self.mask;
        (time > 0).then_some(time as f64)
    }
}

/// A context.
pub(crate) struct OpenGl {
    gl: Functions,
    reset: Option<ResetStatus>,
    enter: Box<dyn FnMut() -> bool>,
    /// Whether the context is gone. There may be another one now, where the same names belong to somebody else.
    is_lost: bool,
    name: String,
    head: &'static str,
    /// What the driver needs after that.
    first: &'static str,
    /// The most lists that a kernel can have, with its results and stops, and the most bytes in one.
    most: (usize, usize),
    latency: f64,
    clock: Option<Clock>,
    programs: Slots<Kernel>,
    buffers: Slots<Memory>,
    work: Slots<Work>,
    spare: Vec<Extra>,
}

/// Whether the driver is a Mesa that reads a changed list in place of its copy, by its `GL_VERSION`. What `mosaic_shader` writes does something
/// about it if `mo_more` is 1: see `aparts` in its `shape.rs`.
fn confuses_copies(version: &str) -> bool {
    let Some((_, mesa)) = version.split_once("Mesa ") else {
        return false;
    };
    let mut numbers = mesa.split(|c: char| !c.is_ascii_digit());
    let [a, b, c] = [(); 3].map(|()| numbers.next().and_then(|n| n.parse().ok()).unwrap_or(0));
    ((23, 1, 0)..=(26, 1, 4)).contains(&(a, b, c))
}

fn gone(what: &str) -> Trouble {
    Trouble::Refused(format!("{what} isn't on the graphics card"))
}

impl OpenGl {
    /// Uses a context.
    ///
    /// # Errors
    /// If it has no compute shaders.
    ///
    /// # Safety
    /// After `enter` has returned `true`, the context must be current on this thread until the next call of this crate, and the functions must be
    /// those of this context.
    pub unsafe fn new(context: &mut Context) -> Result<Self, String> {
        if !(context.enter)() {
            return Err("the context is gone".into());
        }
        let find = &mut context.find;
        // SAFETY: the caller promises that these are the functions.
        let gl = unsafe { Functions::load(&mut **find) }?;
        let reset = [
            c"glGetGraphicsResetStatus",
            c"glGetGraphicsResetStatusKHR",
            c"glGetGraphicsResetStatusEXT",
        ];
        let reset = reset.iter().map(|name| find(name)).find(|f| !f.is_null());
        // SAFETY: all of these have the same type.
        let reset = reset.map(|f| unsafe { std::mem::transmute::<*const c_void, ResetStatus>(f) });
        let text = |what| {
            // SAFETY: gives null or a text that ends with a zero byte and stays as long as the context.
            unsafe {
                let text = (gl.glGetString)(what);
                if text.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(text).to_string_lossy().into_owned()
                }
            }
        };
        let version = text(VERSION);
        let (is_es, number) = match version.strip_prefix("OpenGL ES ") {
            Some(rest) => (true, rest),
            None => (false, &version[..]),
        };
        let mut digits = number.split(|c: char| !c.is_ascii_digit());
        let mut digit = || digits.next().and_then(|d| d.parse().ok()).unwrap_or(0);
        let number: (u32, u32) = (digit(), digit());
        if number < if is_es { (3, 1) } else { (4, 3) } {
            return Err(format!("{version} has no compute shaders"));
        }
        let get = |what| {
            let mut value = 0;
            // SAFETY: there is room for one number.
            unsafe { (gl.glGetIntegerv)(what, &raw mut value) };
            // Some have room for more than fits into a number with a sign.
            value as u32 as usize
        };
        let most = (
            get(MAX_COMPUTE_SHADER_STORAGE_BLOCKS),
            get(MAX_SHADER_STORAGE_BLOCK_SIZE),
        );
        let mut all = Self {
            reset,
            enter: Box::new(|| false),
            is_lost: false,
            name: format!("{}, {version}", text(RENDERER)),
            head: if is_es {
                "#version 310 es\n"
            } else {
                "#version 430\n"
            },
            first: if confuses_copies(&version) {
                "#define mo_more 1\n"
            } else {
                ""
            },
            most,
            latency: f64::INFINITY,
            // SAFETY: the functions are those of the context, which is current.
            clock: unsafe { Clock::new(&gl, is_es, &mut **find) },
            programs: Slots::default(),
            buffers: Slots::default(),
            work: Slots::default(),
            spare: Vec::new(),
            gl,
        };
        // A function may be found although the context doesn't have it.
        let _ = all.check();
        if let Some(reset) = all.reset {
            // SAFETY: at worst this is an error.
            unsafe { reset() };
            if all.check().is_err() {
                all.reset = None;
            }
        }
        if let Some(clock) = &all.clock {
            let marks = clock.marks();
            clock.mark(marks[0]);
            if all.check().is_err() {
                all.clock = None;
            } else {
                clock.free(marks);
            }
        }
        for _ in 0..4 {
            let before = clock();
            let done = all.fence();
            while !all.is_done(done, true).map_err(|_| "the context is gone")? {}
            all.latency = all.latency.min(clock() - before);
        }
        Ok(all)
    }

    /// Uses this from now on to make the context current.
    pub fn enter_with(&mut self, enter: Box<dyn FnMut() -> bool>) {
        self.enter = enter;
    }

    /// Makes the context current, and looks whether everything is still there.
    fn enter(&mut self) -> Result<(), Trouble> {
        // SAFETY: the function belongs to the context, which is current.
        self.is_lost = self.is_lost
            || !(self.enter)()
            || self.reset.is_some_and(|reset| unsafe { reset() } != 0);
        if self.is_lost {
            return Err(Trouble::Lost("the graphics card was reset".into()));
        }
        Ok(())
    }

    /// What the context says about the calls before.
    fn check(&self) -> Result<(), Trouble> {
        let mut first = 0;
        // One error for each part of a driver at most, and endless ones without a context.
        for _ in 0..8 {
            // SAFETY: a plain query.
            match unsafe { (self.gl.glGetError)() } {
                0 => break,
                error if first == 0 => first = error,
                _ => {}
            }
        }
        match first {
            0 => Ok(()),
            CONTEXT_LOST => Err(Trouble::Lost("the graphics card was reset".into())),
            OUT_OF_MEMORY => Err(Trouble::Refused(
                "the graphics card has no more memory".into(),
            )),
            error => Err(Trouble::Refused(format!("OpenGL has the error {error:#x}"))),
        }
    }

    /// Something that is done when everything before it is.
    fn fence(&self) -> Sync {
        // SAFETY: the only arguments that these take.
        unsafe {
            let fence = (self.gl.glFenceSync)(SYNC_GPU_COMMANDS_COMPLETE, 0);
            (self.gl.glFlush)();
            fence
        }
    }

    /// Whether a fence is passed. It is gone then. Waits for a millisecond at most, because without a clock somebody has to see when something ends.
    fn is_done(&self, fence: Sync, wait: bool) -> Result<bool, Trouble> {
        let time = if wait { 1_000_000 } else { 0 };
        // SAFETY: a fence that hasn't been deleted.
        match unsafe { (self.gl.glClientWaitSync)(fence, SYNC_FLUSH_COMMANDS_BIT, time) } {
            TIMEOUT_EXPIRED => Ok(false),
            WAIT_FAILED => Err(Trouble::Lost("the graphics card was reset".into())),
            _ => {
                // SAFETY: nobody uses it any more.
                unsafe { (self.gl.glDeleteSync)(fence) };
                Ok(true)
            }
        }
    }

    /// Does something with a buffer where that disturbs nobody.
    fn with_buffer<T>(&self, name: Name, work: impl FnOnce(&Functions) -> T) -> T {
        let mut before = 0;
        // SAFETY: there is room for a number, and both are buffers or none.
        unsafe {
            (self.gl.glGetIntegerv)(COPY_READ_BUFFER_BINDING, &raw mut before);
            (self.gl.glBindBuffer)(COPY_READ_BUFFER, name);
            let result = work(&self.gl);
            (self.gl.glBindBuffer)(COPY_READ_BUFFER, before as Name);
            result
        }
    }

    fn memory(&self, words: usize) -> Result<Name, Trouble> {
        let bytes = words.max(1).saturating_mul(4);
        if bytes > self.most.1 {
            return Err(Trouble::Refused(
                "a list is too long for the graphics card".into(),
            ));
        }
        // What was wrong before doesn't matter.
        let _ = self.check();
        let mut name = 0;
        // SAFETY: there is room for one name.
        unsafe { (self.gl.glGenBuffers)(1, &raw mut name) };
        self.with_buffer(name, |gl| {
            // SAFETY: a new buffer without content.
            unsafe { (gl.glBufferData)(COPY_READ_BUFFER, bytes as isize, null(), STREAM_COPY) };
        });
        if let Err(trouble) = self.check() {
            self.delete(name);
            return Err(trouble);
        }
        Ok(name)
    }

    fn delete(&self, name: Name) {
        // SAFETY: one name of a buffer, or of nothing. Commands that use it keep it.
        unsafe { (self.gl.glDeleteBuffers)(1, &raw const name) };
    }

    fn delete_extra(&self, extra: Extra) {
        self.delete(extra.least);
        if let Some(clock) = &self.clock {
            clock.free(extra.marks);
        }
    }

    /// Reads words of a buffer that nothing writes to any more.
    fn copy(&self, name: Name, first: usize, count: usize) -> Result<Rc<[u32]>, Trouble> {
        self.with_buffer(name, |gl| {
            // SAFETY: the buffer has these words, and stays mapped while they are copied.
            unsafe {
                let from = (gl.glMapBufferRange)(
                    COPY_READ_BUFFER,
                    first as isize * 4,
                    count as isize * 4,
                    MAP_READ_BIT,
                );
                if from.is_null() {
                    return Err(Trouble::Lost("the graphics card gives nothing back".into()));
                }
                let words = Rc::from(std::slice::from_raw_parts(from.cast::<u32>(), count));
                if (gl.glUnmapBuffer)(COPY_READ_BUFFER) == 0 {
                    return Err(Trouble::Lost("the graphics card lost some memory".into()));
                }
                Ok(words)
            }
        })
    }

    /// Whether a shader or program is right, and otherwise what the compiler says.
    ///
    /// # Safety
    /// The functions must belong to `name`.
    unsafe fn is_right(
        name: Name,
        what: Enum,
        get: unsafe extern "system" fn(Name, Enum, *mut Int),
        log: unsafe extern "system" fn(Name, Int, *mut Int, *mut c_char),
    ) -> Result<(), Trouble> {
        let mut is_right = 0;
        // SAFETY: there is room for a number.
        unsafe { get(name, what, &raw mut is_right) };
        if is_right != 0 {
            return Ok(());
        }
        let mut text = vec![0u8; 4000];
        let mut length = 0;
        // SAFETY: there is room for so many bytes, and for their number.
        unsafe { log(name, 4000, &raw mut length, text.as_mut_ptr().cast()) };
        text.truncate(usize::try_from(length).unwrap_or(0));
        Err(Trouble::Refused(
            String::from_utf8_lossy(&text).into_owned(),
        ))
    }
}

impl Card for OpenGl {
    fn name(&self) -> &str {
        &self.name
    }

    fn latency(&self) -> f64 {
        self.latency
    }

    fn step(&self) -> usize {
        GROUP
    }

    fn program(&mut self, shader: &Shader) -> Result<Program, Trouble> {
        self.enter()?;
        if shader.lists.len() + 2 > self.most.0 {
            return Err(Trouble::Refused(
                "a kernel has too many lists for the graphics card".into(),
            ));
        }
        let gl = &self.gl;
        let parts = [self.head, self.first, &shader.compute];
        let texts = parts.map(|text| text.as_ptr().cast::<c_char>());
        let lengths = parts.map(|text| text.len() as Int);
        // SAFETY: the texts have these lengths. Everything else are names that OpenGL gave.
        unsafe {
            let part = (gl.glCreateShader)(COMPUTE_SHADER);
            (gl.glShaderSource)(part, 3, texts.as_ptr(), lengths.as_ptr());
            (gl.glCompileShader)(part);
            let compiled = Self::is_right(
                part,
                COMPILE_STATUS,
                gl.glGetShaderiv,
                gl.glGetShaderInfoLog,
            );
            let name = (gl.glCreateProgram)();
            let linked = compiled.and_then(|()| {
                (gl.glAttachShader)(name, part);
                (gl.glLinkProgram)(name);
                Self::is_right(name, LINK_STATUS, gl.glGetProgramiv, gl.glGetProgramInfoLog)
            });
            (gl.glDeleteShader)(part);
            if let Err(trouble) = linked {
                (gl.glDeleteProgram)(name);
                return Err(trouble);
            }
            let numbers = (gl.glGetUniformLocation)(name, c"mo_c".as_ptr());
            Ok(Program(self.programs.add(Kernel { name, numbers })))
        }
    }

    fn buffer(&mut self, words: usize, items: usize) -> Result<Buffer, Trouble> {
        self.enter()?;
        let size = words.saturating_mul(items);
        let name = self.memory(size)?;
        Ok(Buffer(self.buffers.add(Memory { name, size })))
    }

    fn write(&mut self, buffer: Buffer, words: &[u32]) -> Result<(), Trouble> {
        self.enter()?;
        let memory = self.buffers.get(buffer.0).ok_or_else(|| gone("a list"))?;
        let (name, count) = (memory.name, words.len().min(memory.size));
        let _ = self.check();
        self.with_buffer(name, |gl| {
            // SAFETY: both have so many words.
            unsafe {
                let size = count as isize * 4;
                (gl.glBufferSubData)(COPY_READ_BUFFER, 0, size, words.as_ptr().cast());
            }
        });
        // Drivers may look for the memory only now.
        self.check()
    }

    fn free(&mut self, buffer: Buffer) {
        if self.enter().is_ok()
            && let Some(memory) = self.buffers.take(buffer.0)
        {
            self.delete(memory.name);
        }
    }

    fn run(&mut self, run: &Run) -> Result<Ticket, Trouble> {
        self.enter()?;
        // What others did wrong in this context doesn't matter.
        let _ = self.check();
        let extra = match self.spare.pop() {
            Some(extra) => extra,
            None => Extra {
                least: self.memory(1)?,
                marks: self.clock.as_ref().map_or([0; 2], Clock::marks),
            },
        };
        let none = u32::MAX;
        self.with_buffer(extra.least, |gl| {
            // SAFETY: the buffer has a word.
            unsafe { (gl.glBufferSubData)(COPY_READ_BUFFER, 0, 4, (&raw const none).cast()) };
        });
        let mut names = vec![extra.least];
        for buffer in [&run.out].into_iter().chain(run.lists) {
            let memory = self.buffers.get(buffer.0).ok_or_else(|| gone("a list"))?;
            names.push(memory.name);
        }
        let kernel = self.programs.get(run.program.0);
        let kernel = kernel.ok_or_else(|| gone("a kernel"))?;
        let gl = &self.gl;
        let mut before = 0;
        // SAFETY: names that OpenGL gave, and as many numbers as announced. The shader only touches items that are there.
        unsafe {
            (gl.glGetIntegerv)(CURRENT_PROGRAM, &raw mut before);
            (gl.glUseProgram)(kernel.name);
            (gl.glUniform4uiv)(
                kernel.numbers,
                (run.numbers.len() / 4) as Int,
                run.numbers.as_ptr(),
            );
            for (i, name) in names.iter().enumerate() {
                (gl.glBindBufferBase)(SHADER_STORAGE_BUFFER, i as u32, *name);
            }
            if let Some(clock) = &self.clock {
                clock.mark(extra.marks[0]);
            }
            (gl.glDispatchCompute)(run.count().div_ceil(GROUP) as u32, 1, 1);
            if let Some(clock) = &self.clock {
                clock.mark(extra.marks[1]);
            }
            // For other kernels, and for reading.
            (gl.glMemoryBarrier)(SHADER_STORAGE_BARRIER_BIT | BUFFER_UPDATE_BARRIER_BIT);
            for i in 0..names.len() {
                (gl.glBindBufferBase)(SHADER_STORAGE_BUFFER, i as u32, 0);
            }
            (gl.glUseProgram)(before as Name);
        }
        if let Err(trouble) = self.check() {
            self.spare.push(extra);
            return Err(trouble);
        }
        let done = self.fence();
        let stumbles = self.clock.as_ref().map_or(0, |clock| clock.stumbles);
        Ok(Ticket(self.work.add(Work {
            done,
            run: Some((extra, names[1], run.shader.result, stumbles)),
            read: None,
        })))
    }

    fn read(&mut self, buffer: Buffer) -> Result<Ticket, Trouble> {
        self.enter()?;
        let done = self.fence();
        Ok(Ticket(self.work.add(Work {
            done,
            run: None,
            read: Some(buffer),
        })))
    }

    fn answer(&mut self, ticket: Ticket, wait: bool) -> Result<Option<Answer>, Trouble> {
        self.enter()?;
        let work = self.work.get(ticket.0).ok_or_else(|| gone("some work"))?;
        let (done, run, read) = (work.done, work.run, work.read);
        if !self.is_done(done, wait)? {
            return Ok(None);
        }
        self.work.take(ticket.0);
        let mut answer = Answer::default();
        if let Some((extra, out, words, stumbles)) = run {
            let at = self.copy(extra.least, 0, 1)?[0];
            if at != u32::MAX {
                answer.stopped = Some(at as usize);
                answer.words = self.copy(out, at as usize * words, 1)?;
            }
            if let Some(clock) = &mut self.clock {
                answer.time = clock.between(&self.gl, extra.marks, stumbles);
            }
            self.spare.push(extra);
        }
        if let Some(buffer) = read {
            let memory = self.buffers.get(buffer.0).ok_or_else(|| gone("a list"))?;
            let (name, size) = (memory.name, memory.size);
            answer.words = self.copy(name, 0, size)?;
        }
        Ok(Some(answer))
    }

    fn forget(&mut self, ticket: Ticket) {
        if self.enter().is_ok()
            && let Some(work) = self.work.take(ticket.0)
        {
            // SAFETY: nobody uses it any more.
            unsafe { (self.gl.glDeleteSync)(work.done) };
            if let Some((extra, ..)) = work.run {
                self.delete_extra(extra);
            }
        }
    }
}

impl Drop for OpenGl {
    fn drop(&mut self) {
        // The context may go on without this. If it is lost, everything is gone with it.
        if self.enter().is_err() {
            return;
        }
        for memory in std::mem::take(&mut self.buffers).into_iter() {
            self.delete(memory.name);
        }
        for extra in std::mem::take(&mut self.spare) {
            self.delete_extra(extra);
        }
        for work in std::mem::take(&mut self.work).into_iter() {
            // SAFETY: names that OpenGL gave.
            unsafe { (self.gl.glDeleteSync)(work.done) };
            if let Some((extra, ..)) = work.run {
                self.delete_extra(extra);
            }
        }
        for kernel in std::mem::take(&mut self.programs).into_iter() {
            // SAFETY: a program that nothing uses now.
            unsafe { (self.gl.glDeleteProgram)(kernel.name) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
