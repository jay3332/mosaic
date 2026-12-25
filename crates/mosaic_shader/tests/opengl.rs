//! Runs functions as GLSL 3.30 with the OpenGL of macOS, without a window, and compares them with the interpreter.
#![cfg(target_os = "macos")]

mod common;
#[path = "../../../ci/left_out.rs"]
mod left_out;

use left_out::left_out;
use std::ffi::{CString, c_char, c_int, c_uint, c_void};
use std::ptr::{null, null_mut};

use common::entries::{GLSL_VERTEX, TEXTURE_WIDTH, from_pixels, glsl, results};
use common::pictures::{HEIGHT, Picture, Texture, WIDTH, pictures};
use common::random::{random_cases, seeds};
use common::rounds::random_loops;
use common::{Case, Judge, translated};
use mosaic_ir::Program;
use mosaic_shader::{Language, translate};

// From <OpenGL/OpenGL.h> and <OpenGL/gl3.h>.
#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLChoosePixelFormat(
        wanted: *const c_int,
        format: *mut *mut c_void,
        count: *mut c_int,
    ) -> c_int;
    fn CGLCreateContext(
        format: *mut c_void,
        share: *mut c_void,
        context: *mut *mut c_void,
    ) -> c_int;
    fn CGLDestroyPixelFormat(format: *mut c_void) -> c_int;
    fn CGLSetCurrentContext(context: *mut c_void) -> c_int;
    fn CGLDestroyContext(context: *mut c_void) -> c_int;
    fn glGetString(name: c_uint) -> *const c_char;
    fn glGetError() -> c_uint;
    fn glCreateShader(kind: c_uint) -> c_uint;
    fn glShaderSource(
        shader: c_uint,
        count: c_int,
        texts: *const *const c_char,
        lengths: *const c_int,
    );
    fn glCompileShader(shader: c_uint);
    fn glGetShaderiv(shader: c_uint, name: c_uint, value: *mut c_int);
    fn glGetShaderInfoLog(shader: c_uint, size: c_int, length: *mut c_int, text: *mut c_char);
    fn glCreateProgram() -> c_uint;
    fn glAttachShader(program: c_uint, shader: c_uint);
    fn glLinkProgram(program: c_uint);
    fn glGetProgramiv(program: c_uint, name: c_uint, value: *mut c_int);
    fn glUseProgram(program: c_uint);
    fn glDeleteProgram(program: c_uint);
    fn glDeleteShader(shader: c_uint);
    fn glGetUniformLocation(program: c_uint, name: *const c_char) -> c_int;
    fn glUniform4fv(place: c_int, count: c_int, values: *const f32);
    fn glGenTextures(count: c_int, names: *mut c_uint);
    fn glDeleteTextures(count: c_int, names: *const c_uint);
    fn glBindTexture(target: c_uint, texture: c_uint);
    fn glTexParameteri(target: c_uint, name: c_uint, value: c_int);
    fn glTexImage2D(
        target: c_uint,
        level: c_int,
        inside: c_int,
        width: c_int,
        height: c_int,
        border: c_int,
        format: c_uint,
        kind: c_uint,
        data: *const c_void,
    );
    fn glGenFramebuffers(count: c_int, names: *mut c_uint);
    fn glDeleteFramebuffers(count: c_int, names: *const c_uint);
    fn glBindFramebuffer(target: c_uint, framebuffer: c_uint);
    fn glFramebufferTexture2D(
        target: c_uint,
        attachment: c_uint,
        kind: c_uint,
        texture: c_uint,
        level: c_int,
    );
    fn glGenVertexArrays(count: c_int, names: *mut c_uint);
    fn glBindVertexArray(array: c_uint);
    fn glViewport(x: c_int, y: c_int, width: c_int, height: c_int);
    fn glClearColor(red: f32, green: f32, blue: f32, alpha: f32);
    fn glClear(what: c_uint);
    fn glDrawArrays(kind: c_uint, first: c_int, count: c_int);
    fn glReadPixels(
        x: c_int,
        y: c_int,
        width: c_int,
        height: c_int,
        format: c_uint,
        kind: c_uint,
        data: *mut c_void,
    );
}

const TEXTURE_2D: c_uint = 0x0de1;
const FRAMEBUFFER: c_uint = 0x8d40;
const VERTEX_SHADER: c_uint = 0x8b31;
const FRAGMENT_SHADER: c_uint = 0x8b30;
const UNSIGNED_BYTE: c_uint = 0x1401;
const UNSIGNED_INT: c_uint = 0x1405;
const RED_INTEGER: c_uint = 0x8d94;
const RGBA: c_uint = 0x1908;
const RGBA_INTEGER: c_uint = 0x8d99;
const R32UI: c_int = 0x8236;
const RGBA32UI: c_int = 0x8d70;
const RGBA8: c_int = 0x8058;

/// OpenGL on this thread.
struct Context(*mut c_void);

impl Context {
    fn new() -> Option<Self> {
        // OpenGL 3.2 or later without its old parts, on a graphics card.
        let wanted = [99, 0x3200, 73, 0];
        let (mut format, mut context, mut count) = (null_mut(), null_mut(), 0);
        // SAFETY: the list ends with 0, and the rest are places for one value each.
        unsafe {
            if CGLChoosePixelFormat(wanted.as_ptr(), &mut format, &mut count) != 0
                || format.is_null()
            {
                return None;
            }
            let failed = CGLCreateContext(format, null_mut(), &mut context) != 0;
            CGLDestroyPixelFormat(format);
            if failed || CGLSetCurrentContext(context) != 0 {
                return None;
            }
            let mut array = 0;
            glGenVertexArrays(1, &mut array);
            glBindVertexArray(array);
            println!(
                "{}",
                std::ffi::CStr::from_ptr(glGetString(0x1f01)).to_string_lossy()
            );
        }
        Some(Self(context))
    }

    /// Draws with shaders and reads what they painted, from below.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        name: &str,
        texts: [&str; 2],
        arguments: Option<&[u32]>,
        behind: Option<&Texture>,
        numbers: &[(&str, &[[f32; 4]])],
        height: usize,
        width: usize,
        format: (c_int, c_uint, c_uint),
        out: &mut [u8],
    ) {
        let size = if format.2 == UNSIGNED_INT { 16 } else { 4 };
        assert_eq!(out.len(), width * height * size);
        let (wide, high) = (width as c_int, height as c_int);
        // SAFETY: the context is current as long as `self` is there. Every pointer is to as much as the size next to it says, texts have
        // their length, and names are those that OpenGL gave.
        unsafe {
            let program = glCreateProgram();
            for (kind, text) in [VERTEX_SHADER, FRAGMENT_SHADER].into_iter().zip(texts) {
                let shader = glCreateShader(kind);
                glShaderSource(shader, 1, &text.as_ptr().cast(), &(text.len() as c_int));
                glCompileShader(shader);
                let mut done = 0;
                glGetShaderiv(shader, 0x8b81, &mut done);
                if done == 0 {
                    let mut log = vec![0u8; 4096];
                    let mut length = 0;
                    glGetShaderInfoLog(shader, 4096, &mut length, log.as_mut_ptr().cast());
                    panic!(
                        "{name}: {}",
                        String::from_utf8_lossy(&log[..length as usize])
                    );
                }
                glAttachShader(program, shader);
                glDeleteShader(shader);
            }
            glLinkProgram(program);
            let mut done = 0;
            glGetProgramiv(program, 0x8b82, &mut done);
            assert!(done != 0, "{name} isn't linked");
            glUseProgram(program);
            for (name, values) in numbers {
                let name = CString::new(*name).expect("no zeros");
                let place = glGetUniformLocation(program, name.as_ptr());
                glUniform4fv(place, values.len() as c_int, values.as_ptr().cast());
            }
            let mut textures = [0; 2];
            glGenTextures(2, textures.as_mut_ptr());
            let texture = |name, inside, format, kind, height, data| {
                glBindTexture(TEXTURE_2D, name);
                glTexParameteri(TEXTURE_2D, 0x2801, 0x2600);
                glTexParameteri(TEXTURE_2D, 0x2800, 0x2600);
                glTexImage2D(TEXTURE_2D, 0, inside, wide, height, 0, format, kind, data);
            };
            texture(textures[0], format.0, format.1, format.2, high, null());
            let mut framebuffer = 0;
            glGenFramebuffers(1, &mut framebuffer);
            glBindFramebuffer(FRAMEBUFFER, framebuffer);
            glFramebufferTexture2D(FRAMEBUFFER, 0x8ce0, TEXTURE_2D, textures[0], 0);
            if let Some(arguments) = arguments {
                let mut words = arguments.to_vec();
                words.resize((words.len() + 1).next_multiple_of(width), 0);
                let rows = (words.len() / width) as c_int;
                texture(
                    textures[1],
                    R32UI,
                    RED_INTEGER,
                    UNSIGNED_INT,
                    rows,
                    words.as_ptr().cast(),
                );
            }
            if let Some(behind) = behind {
                assert_eq!(behind.bytes.len(), behind.width * behind.height * 4);
                glBindTexture(TEXTURE_2D, textures[1]);
                glTexParameteri(TEXTURE_2D, 0x2801, 0x2600);
                glTexParameteri(TEXTURE_2D, 0x2800, 0x2600);
                glTexImage2D(
                    TEXTURE_2D,
                    0,
                    RGBA8,
                    behind.width as c_int,
                    behind.height as c_int,
                    0,
                    RGBA,
                    UNSIGNED_BYTE,
                    behind.bytes.as_ptr().cast(),
                );
            }
            glViewport(0, 0, wide, high);
            if arguments.is_none() {
                glClearColor(0.0, 0.0, 0.0, 0.0);
                glClear(0x4000);
                glDrawArrays(5, 0, 4);
            } else {
                glDrawArrays(4, 0, 3);
            }
            glReadPixels(
                0,
                0,
                wide,
                high,
                format.1,
                format.2,
                out.as_mut_ptr().cast(),
            );
            assert_eq!(glGetError(), 0, "{name}");
            glDeleteFramebuffers(1, &framebuffer);
            glDeleteTextures(2, textures.as_ptr());
            glDeleteProgram(program);
        }
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        // SAFETY: nobody uses it any more.
        unsafe {
            CGLSetCurrentContext(null_mut());
            CGLDestroyContext(self.0);
        }
    }
}

const VERSION: &str = "#version 330 core\n";

fn compare(program: &Program, cases: &[Case]) {
    let Some(context) = Context::new() else {
        left_out("there is no OpenGL");
        return;
    };
    let mut judge = Judge::new("OpenGL", false);
    for case in cases {
        let module = translated(program, std::slice::from_ref(case), Language::Glsl);
        let words = run(&context, &module, case);
        judge.compare(case, &module, 0, &words);
    }
    judge.finish();
}

#[test]
fn functions_do_the_same_as_in_the_interpreter() {
    let (program, cases) = common::cases();
    compare(&program, &cases);
}

#[test]
fn random_functions_do_the_same() {
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_cases(seed, 60, false);
        compare(&program, &cases);
    }
}

#[test]
fn loops_stop_after_so_many_rounds() {
    for seed in seeds() {
        println!("seed {seed}");
        let (program, cases) = random_loops(seed, 60);
        compare(&program, &cases);
    }
}

fn run(context: &Context, module: &mosaic_shader::Module, case: &Case) -> Vec<u32> {
    let height = (case.inputs.len() * results(module, 0).div_ceil(4)).div_ceil(TEXTURE_WIDTH);
    let mut out = vec![0; TEXTURE_WIDTH * height * 16];
    let texts = [
        VERSION.to_owned() + GLSL_VERTEX,
        VERSION.to_owned() + &glsl(module, 0, case),
    ];
    let format = (RGBA32UI, RGBA_INTEGER, UNSIGNED_INT);
    context.draw(
        &case.name,
        [&texts[0], &texts[1]],
        Some(&case.inputs.concat()),
        None,
        &[],
        height,
        TEXTURE_WIDTH,
        format,
        &mut out,
    );
    let pixels: Vec<_> = out
        .as_chunks()
        .0
        .iter()
        .map(|word| u32::from_ne_bytes(*word))
        .collect();
    from_pixels(module, 0, case, &pixels)
}

/// What `mosaic_gpu` puts before shaders for vertices, and for pixels.
const COMMON: &str = "#version 330 core
precision highp float;precision highp int;precision highp sampler2D;
uniform vec4 target;uniform vec4 u[16];uniform sampler2D t0,t1,t2,t3,t4;
";
const PLACE: &str =
    "vec4 place(vec2 p){return vec4(p.x*target.x-1.,target.z*(p.y*target.y-1.),0.,1.);}\n";
const PIXEL: &str = "vec2 pixel(){return vec2(gl_FragCoord.x,target.z<0.?target.w-gl_FragCoord.y:gl_FragCoord.y);}\n";

#[test]
fn functions_paint_rectangles() {
    let Some(context) = Context::new() else {
        left_out("there is no OpenGL");
        return;
    };
    for picture in pictures() {
        paint(&context, &picture);
    }
}

fn paint(context: &Context, picture: &Picture) {
    let [vertex, fragment] = &picture.pixel.glsl;
    let texts = [
        [COMMON, PLACE, vertex].concat(),
        [COMMON, PIXEL, fragment].concat(),
    ];
    for (i, draw) in picture.draws.iter().enumerate() {
        // Textures have the first row at the top, and windows at the bottom.
        for up in [1.0, -1.0] {
            let target = [[2.0 / WIDTH as f32, 2.0 / HEIGHT as f32, up, HEIGHT as f32]];
            let mut found = vec![0; WIDTH * HEIGHT * 4];
            let numbers = [("target", &target[..]), ("u", &draw.numbers)];
            context.draw(
                "picture",
                [&texts[0], &texts[1]],
                None,
                picture.behind.as_ref(),
                &numbers,
                HEIGHT,
                WIDTH,
                (RGBA8, RGBA, UNSIGNED_BYTE),
                &mut found,
            );
            if up < 0.0 {
                let rows: Vec<_> = found.chunks(WIDTH * 4).rev().collect();
                found = rows.concat();
            }
            draw.compare(&format!("OpenGL, {} {i}, {up}", picture.name), &found);
        }
    }
}
