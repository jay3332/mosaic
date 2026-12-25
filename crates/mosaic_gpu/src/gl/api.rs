//! The functions of OpenGL that are needed, found by name.
//!
//! In browsers they are imports of the WebAssembly module, which `web/gl.js` implements with WebGL 2.

#[cfg(not(target_arch = "wasm32"))]
use std::ffi::CStr;
use std::ffi::{c_char, c_void};

#[cfg(not(target_arch = "wasm32"))]
use crate::names::fill;

pub type Enum = u32;
pub type Int = i32;
pub type Name = u32;

/// Declares the table, and how to fill it.
macro_rules! functions {
    ({$($name:ident($($arg:ident: $t:ty),* $(,)?) $(-> $r:ty)?;)*} native {$($own:ident($($oarg:ident: $ot:ty),* $(,)?) $(-> $or:ty)?;)*} optional {$($more:ident($($marg:ident: $mt:ty),* $(,)?) $(-> $mr:ty)?;)*}) => {
        /// OpenGL's functions, with the names and types of the C headers.
        #[allow(non_snake_case)]
        #[repr(C)]
        pub struct Api {
            $(pub $name: unsafe extern "system" fn($($t),*) $(-> $r)?,)*
            $(#[cfg(not(target_arch = "wasm32"))] pub $own: unsafe extern "system" fn($($ot),*) $(-> $or)?,)*
            $(pub $more: Option<unsafe extern "system" fn($($mt),*) $(-> $mr)?>,)*
        }

        #[cfg(not(target_arch = "wasm32"))]
        impl Api {
            /// Finds all functions, or says which one is missing.
            ///
            /// # Safety
            /// `find` must return null, or the function of OpenGL with that name, which must stay valid.
            pub unsafe fn load(find: &mut dyn FnMut(&CStr) -> *const c_void) -> Result<Self, String> {
                // SAFETY: the functions have these names, and so these types. Those that aren't options were found.
                unsafe { fill!(Api, find, $($name)* $($own)*, optional $($more)*) }
            }
        }

        #[cfg(target_arch = "wasm32")]
        mod imports {
            use super::*;
            #[link(wasm_import_module = "mosaic_gl")]
            unsafe extern "system" {
                $(pub fn $name($($arg: $t),*) $(-> $r)?;)*
                $(pub fn $more($($marg: $mt),*) $(-> $mr)?;)*
            }
        }

        #[cfg(target_arch = "wasm32")]
        impl Api {
            /// The functions that the page provides.
            pub fn imported() -> Self {
                Self {
                    $($name: imports::$name,)*
                    $($more: Some(imports::$more),)*
                }
            }
        }
    };
}

// What the page has instead of functions that return texts.
#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "mosaic_gl")]
unsafe extern "C" {
    /// Writes at most `room` bytes of a text of the context, in UTF-8, and returns how many.
    pub fn glText(what: Enum, out: *mut u8, room: usize) -> usize;
    /// Turns on an extension and returns 1, or 0 if there is none with this name.
    pub fn glExtension(name: *const u8, length: usize) -> u32;
    /// Changes the size of the canvas, if it is another one.
    pub fn glResize(width: u32, height: u32);
}

functions! {
    {
    glActiveTexture(unit: Enum);
    glAttachShader(program: Name, shader: Name);
    glBindBuffer(target: Enum, buffer: Name);
    glBindFramebuffer(target: Enum, framebuffer: Name);
    glBindRenderbuffer(target: Enum, renderbuffer: Name);
    glBindTexture(target: Enum, texture: Name);
    glBindVertexArray(array: Name);
    glBlendFuncSeparate(source: Enum, destination: Enum, source_alpha: Enum, destination_alpha: Enum);
    glBlitFramebuffer(sx0: Int, sy0: Int, sx1: Int, sy1: Int, dx0: Int, dy0: Int, dx1: Int, dy1: Int, mask: u32, filter: Enum);
    glBufferData(target: Enum, size: isize, data: *const c_void, usage: Enum);
    glBufferSubData(target: Enum, offset: isize, size: isize, data: *const c_void);
    glClear(mask: u32);
    glClearColor(r: f32, g: f32, b: f32, a: f32);
    glCompileShader(shader: Name);
    glCreateProgram() -> Name;
    glCreateShader(kind: Enum) -> Name;
    glCullFace(mode: Enum);
    glDeleteBuffers(n: Int, names: *const Name);
    glDeleteFramebuffers(n: Int, names: *const Name);
    glDeleteProgram(program: Name);
    glDeleteRenderbuffers(n: Int, names: *const Name);
    glDeleteShader(shader: Name);
    glDeleteTextures(n: Int, names: *const Name);
    glDeleteVertexArrays(n: Int, names: *const Name);
    glDepthMask(on: u8);
    glDisable(what: Enum);
    glDrawArraysInstanced(mode: Enum, first: Int, count: Int, instances: Int);
    glDrawBuffers(n: Int, buffers: *const Enum);
    glDrawElementsInstanced(mode: Enum, count: Int, kind: Enum, offset: *const c_void, instances: Int);
    glEnable(what: Enum);
    glEnableVertexAttribArray(index: u32);
    glFlush();
    glFramebufferRenderbuffer(target: Enum, attachment: Enum, kind: Enum, renderbuffer: Name);
    glFramebufferTexture2D(target: Enum, attachment: Enum, kind: Enum, texture: Name, level: Int);
    glFrontFace(mode: Enum);
    glGenBuffers(n: Int, names: *mut Name);
    glGenFramebuffers(n: Int, names: *mut Name);
    glGenRenderbuffers(n: Int, names: *mut Name);
    glGenTextures(n: Int, names: *mut Name);
    glGenVertexArrays(n: Int, names: *mut Name);
    glGenerateMipmap(target: Enum);
    glGetError() -> Enum;
    glGetIntegerv(what: Enum, out: *mut Int);
    glGetProgramInfoLog(program: Name, size: Int, len: *mut Int, text: *mut c_char);
    glGetProgramiv(program: Name, what: Enum, out: *mut Int);
    glGetShaderInfoLog(shader: Name, size: Int, len: *mut Int, text: *mut c_char);
    glGetShaderiv(shader: Name, what: Enum, out: *mut Int);
    glGetUniformLocation(program: Name, name: *const c_char) -> Int;
    glLinkProgram(program: Name);
    glPixelStorei(what: Enum, value: Int);
    glReadBuffer(buffer: Enum);
    glReadPixels(x: Int, y: Int, width: Int, height: Int, format: Enum, kind: Enum, out: *mut c_void);
    glRenderbufferStorageMultisample(target: Enum, samples: Int, format: Enum, width: Int, height: Int);
    glScissor(x: Int, y: Int, width: Int, height: Int);
    glShaderSource(shader: Name, n: Int, texts: *const *const c_char, lengths: *const Int);
    glTexImage2D(target: Enum, level: Int, internal: Int, width: Int, height: Int, border: Int, format: Enum, kind: Enum, data: *const c_void);
    glTexParameteri(target: Enum, what: Enum, value: Int);
    glTexSubImage2D(target: Enum, level: Int, x: Int, y: Int, width: Int, height: Int, format: Enum, kind: Enum, data: *const c_void);
    glUniform1i(location: Int, value: Int);
    glUniform4fv(location: Int, n: Int, values: *const f32);
    glUseProgram(program: Name);
    glVertexAttribDivisor(index: u32, divisor: u32);
    glVertexAttribIPointer(index: u32, size: Int, kind: Enum, stride: Int, offset: *const c_void);
    glVertexAttribPointer(index: u32, size: Int, kind: Enum, normalized: u8, stride: Int, offset: *const c_void);
    glViewport(x: Int, y: Int, width: Int, height: Int);
    }
    native {
    glGetString(what: Enum) -> *const c_char;
    glGetStringi(what: Enum, index: u32) -> *const c_char;
    }
    optional {
    glGetGraphicsResetStatus() -> Enum;
    glInvalidateFramebuffer(target: Enum, n: Int, attachments: *const Enum);
    }
}

/// Functions that give programs as the driver has compiled them, and take them back.
#[cfg(not(target_arch = "wasm32"))]
#[allow(non_snake_case)]
#[derive(Clone, Copy)]
pub struct Binaries {
    pub glProgramParameteri: unsafe extern "system" fn(Name, Enum, Int),
    pub glGetProgramBinary: unsafe extern "system" fn(Name, Int, *mut Int, *mut Enum, *mut c_void),
    pub glProgramBinary: unsafe extern "system" fn(Name, Enum, *const c_void, Int),
}

#[cfg(not(target_arch = "wasm32"))]
impl Binaries {
    /// Finds them, or `None` if one is missing.
    ///
    /// # Safety
    /// `find` must return null, or the function of OpenGL with that name, which must stay valid.
    pub unsafe fn load(find: &mut dyn FnMut(&CStr) -> *const c_void) -> Option<Self> {
        let names = [
            c"glProgramParameteri",
            c"glGetProgramBinary",
            c"glProgramBinary",
        ];
        let [parameter, get, set] = names.map(find);
        if parameter.is_null() || get.is_null() || set.is_null() {
            return None;
        }
        // SAFETY: none is null, and functions with these names have these types.
        unsafe {
            Some(Self {
                glProgramParameteri: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(Name, Enum, Int),
                >(parameter),
                glGetProgramBinary: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(Name, Int, *mut Int, *mut Enum, *mut c_void),
                >(get),
                glProgramBinary: std::mem::transmute::<
                    *const c_void,
                    unsafe extern "system" fn(Name, Enum, *const c_void, Int),
                >(set),
            })
        }
    }
}

/// Numbers from the C headers.
pub mod c {
    #![allow(missing_docs)]
    use super::Enum;

    pub const LINES: Enum = 0x0001;
    pub const TRIANGLES: Enum = 0x0004;
    pub const TRIANGLE_STRIP: Enum = 0x0005;
    pub const DEPTH_BUFFER_BIT: Enum = 0x0100;
    pub const OUT_OF_MEMORY: Enum = 0x0505;
    pub const COLOR_BUFFER_BIT: Enum = 0x4000;
    pub const ZERO: Enum = 0;
    pub const ONE: Enum = 1;
    pub const SRC_COLOR: Enum = 0x0300;
    pub const ONE_MINUS_SRC_COLOR: Enum = 0x0301;
    pub const ONE_MINUS_SRC_ALPHA: Enum = 0x0303;
    pub const BACK_LEFT: Enum = 0x0402;
    pub const FRONT: Enum = 0x0404;
    pub const BACK: Enum = 0x0405;
    pub const CW: Enum = 0x0900;
    pub const CCW: Enum = 0x0901;
    pub const CULL_FACE: Enum = 0x0b44;
    pub const DEPTH_TEST: Enum = 0x0b71;
    pub const DITHER: Enum = 0x0bd0;
    pub const BLEND: Enum = 0x0be2;
    pub const SCISSOR_TEST: Enum = 0x0c11;
    pub const UNPACK_ALIGNMENT: Enum = 0x0cf5;
    pub const MAX_TEXTURE_SIZE: Enum = 0x0d33;
    pub const TEXTURE_2D: Enum = 0x0de1;
    pub const UNSIGNED_BYTE: Enum = 0x1401;
    pub const SHORT: Enum = 0x1402;
    pub const UNSIGNED_SHORT: Enum = 0x1403;
    pub const UNSIGNED_INT: Enum = 0x1405;
    pub const FLOAT: Enum = 0x1406;
    pub const HALF_FLOAT: Enum = 0x140b;
    pub const COLOR: Enum = 0x1800;
    pub const DEPTH_COMPONENT: Enum = 0x1902;
    pub const RED: Enum = 0x1903;
    pub const RGBA: Enum = 0x1908;
    pub const VENDOR: Enum = 0x1f00;
    pub const RENDERER: Enum = 0x1f01;
    pub const VERSION: Enum = 0x1f02;
    #[cfg(not(target_arch = "wasm32"))]
    pub const EXTENSIONS: Enum = 0x1f03;
    pub const NEAREST: Int = 0x2600;
    pub const LINEAR: Int = 0x2601;
    pub const LINEAR_MIPMAP_LINEAR: Int = 0x2703;
    pub const TEXTURE_MAG_FILTER: Enum = 0x2800;
    pub const TEXTURE_MIN_FILTER: Enum = 0x2801;
    pub const TEXTURE_WRAP_S: Enum = 0x2802;
    pub const TEXTURE_WRAP_T: Enum = 0x2803;
    pub const REPEAT: Int = 0x2901;
    pub const MIRRORED_REPEAT: Int = 0x8370;
    pub const RGBA8: Enum = 0x8058;
    pub const CLAMP_TO_EDGE: Int = 0x812f;
    pub const TEXTURE_MAX_LEVEL: Enum = 0x813d;
    pub const DEPTH_COMPONENT24: Enum = 0x81a6;
    #[cfg(not(target_arch = "wasm32"))]
    pub const NUM_EXTENSIONS: Enum = 0x821d;
    pub const R8: Enum = 0x8229;
    pub const TEXTURE0: Enum = 0x84c0;
    pub const RGBA32F: Enum = 0x8814;
    pub const RGBA16F: Enum = 0x881a;
    pub const ARRAY_BUFFER: Enum = 0x8892;
    pub const ELEMENT_ARRAY_BUFFER: Enum = 0x8893;
    pub const STREAM_DRAW: Enum = 0x88e0;
    pub const STATIC_DRAW: Enum = 0x88e4;
    pub const FRAGMENT_SHADER: Enum = 0x8b30;
    pub const VERTEX_SHADER: Enum = 0x8b31;
    pub const COMPILE_STATUS: Enum = 0x8b81;
    pub const LINK_STATUS: Enum = 0x8b82;
    pub const INFO_LOG_LENGTH: Enum = 0x8b84;
    #[cfg(not(target_arch = "wasm32"))]
    pub const PROGRAM_BINARY_RETRIEVABLE_HINT: Enum = 0x8257;
    #[cfg(not(target_arch = "wasm32"))]
    pub const PROGRAM_BINARY_LENGTH: Enum = 0x8741;
    #[cfg(not(target_arch = "wasm32"))]
    pub const NUM_PROGRAM_BINARY_FORMATS: Enum = 0x87fe;
    pub const READ_FRAMEBUFFER: Enum = 0x8ca8;
    pub const DRAW_FRAMEBUFFER: Enum = 0x8ca9;
    pub const NONE: Enum = 0;
    pub const COLOR_ATTACHMENT0: Enum = 0x8ce0;
    pub const DEPTH_ATTACHMENT: Enum = 0x8d00;
    pub const RENDERBUFFER: Enum = 0x8d41;
    pub const MAX_SAMPLES: Enum = 0x8d57;

    use super::Int;
}
