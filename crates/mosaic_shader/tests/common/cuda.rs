//! A card of NVIDIA through the library of its driver, and compilers for it: the library NVRTC and the programs `nvcc` and `clang++`.
//!
//! All of them are looked for when a test runs, so tests can be built and run without them, and then say what is missing. `MOSAIC_NVRTC` and
//! `MOSAIC_NVCC` are the paths of compilers that aren't where they usually are, and `MOSAIC_CUDA_OPTIONS` has more options for them. Clang is
//! only used if `MOSAIC_CLANG` says where it is, because many can't make programs for cards.

#[path = "../../../../ci/left_out.rs"]
#[allow(clippy::duplicate_mod)] // Tests include this file beside others that have it.
mod left_out;

use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_void};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::ptr::{null, null_mut};

use mosaic_shader::CUDA_OPTIONS;

use super::kernels::Given;
use left_out::left_out;

unsafe extern "C" {
    fn dlopen(name: *const c_char, how: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *const c_void;
}

type Pointer = *mut c_void;
/// An address on the card.
type Address = u64;

/// Declares functions of a library that all give a number, which is 0 if they did what they should.
macro_rules! library {
    ($library:ident { $($name:ident($($t:ty),*);)* }) => {
        #[allow(non_snake_case)]
        #[derive(Clone, Copy)]
        struct $library { $($name: unsafe extern "C" fn($($t),*) -> c_int,)* }

        impl $library {
            /// Opens the first of these that is there. It stays open until the program ends.
            fn open(names: &[String]) -> Option<Self> {
                let library = names.iter().find_map(|name| {
                    let name = CString::new(name.as_str()).ok()?;
                    // SAFETY: the name ends with a zero byte. Both libraries are made for being opened like this.
                    let library = unsafe { dlopen(name.as_ptr(), 2) };
                    (!library.is_null()).then_some(library)
                })?;
                Some(Self { $($name: {
                    let name = CString::new(stringify!($name)).ok()?;
                    // SAFETY: the library is open, and the name ends with a zero byte.
                    let found = unsafe { dlsym(library, name.as_ptr()) };
                    if found.is_null() {
                        return None;
                    }
                    // SAFETY: the function with this name has this type in the headers of CUDA.
                    unsafe { std::mem::transmute::<*const c_void, unsafe extern "C" fn($($t),*) -> c_int>(found) }
                },)* })
            }
        }
    };
}

// From <nvrtc.h>.
library! { Nvrtc {
    nvrtcVersion(*mut c_int, *mut c_int);
    nvrtcCreateProgram(*mut Pointer, *const c_char, *const c_char, c_int, *const *const c_char, *const *const c_char);
    nvrtcCompileProgram(Pointer, c_int, *const *const c_char);
    nvrtcGetPTXSize(Pointer, *mut usize);
    nvrtcGetPTX(Pointer, *mut c_char);
    nvrtcGetProgramLogSize(Pointer, *mut usize);
    nvrtcGetProgramLog(Pointer, *mut c_char);
    nvrtcDestroyProgram(*mut Pointer);
} }

// From <cuda.h>, where names without `_v2` stand for these.
library! { Driver {
    cuInit(c_uint);
    cuDriverGetVersion(*mut c_int);
    cuDeviceGet(*mut c_int, c_int);
    cuDeviceGetName(*mut c_char, c_int, c_int);
    cuDeviceGetAttribute(*mut c_int, c_int, c_int);
    cuCtxCreate_v2(*mut Pointer, c_uint, c_int);
    cuCtxDestroy_v2(Pointer);
    cuCtxSynchronize();
    cuModuleLoadDataEx(*mut Pointer, *const c_void, c_uint, *mut c_int, *mut Pointer);
    cuModuleGetFunction(*mut Pointer, Pointer, *const c_char);
    cuModuleUnload(Pointer);
    cuMemAlloc_v2(*mut Address, usize);
    cuMemFree_v2(Address);
    cuMemcpyHtoD_v2(Address, *const c_void, usize);
    cuMemcpyDtoH_v2(*mut c_void, Address, usize);
    cuLaunchKernel(Pointer, c_uint, c_uint, c_uint, c_uint, c_uint, c_uint, c_uint, Pointer, *mut Pointer, *mut Pointer);
    cuEventCreate(*mut Pointer, c_uint);
    cuEventRecord(Pointer, Pointer);
    cuEventElapsedTime(*mut f32, Pointer, Pointer);
    cuEventDestroy_v2(Pointer);
    cuGetErrorName(c_int, *mut *const c_char);
} }

/// Something that makes PTX of C++ for cards.
pub struct Compiler {
    kind: Kind,
    /// What it is, with its version.
    pub name: String,
}

enum Kind {
    Nvrtc(Nvrtc),
    Nvcc(PathBuf),
    Clang(PathBuf),
}

/// What an option for NVRTC and `nvcc` is for clang, whose quotients are exact and which keeps numbers near zero, if nobody says otherwise.
fn for_clang(option: &str) -> Vec<String> {
    let own = match option {
        "-fmad=false" => "-ffp-contract=off",
        "-fmad=true" => "-ffp-contract=fast",
        "-ftz=true" => "-fgpu-flush-denormals-to-zero",
        "-prec-div=false" => "-mllvm -nvptx-prec-divf32=1",
        "-ftz=false" | "-prec-div=true" => "",
        // What `QUIET` says, `x = x`, `x == x`, and that it doesn't know all of a new version of CUDA.
        _ if option.starts_with("-diag-suppress") => {
            "-Wno-unused-function -Wno-unused-variable -Wno-unused-but-set-variable -Wno-self-assign -Wno-tautological-compare -Wno-unknown-cuda-version"
        }
        _ => return vec![option.replace("-arch=compute_", "--cuda-gpu-arch=sm_")],
    };
    own.split_whitespace().map(String::from).collect()
}

impl Compiler {
    /// Those that are here.
    pub fn all() -> Vec<Self> {
        let all: Vec<_> = [Self::nvrtc(), Self::nvcc(), Self::clang()]
            .into_iter()
            .flatten()
            .collect();
        if all.is_empty() {
            left_out(
                "there is no NVRTC, nvcc or clang; MOSAIC_NVRTC, MOSAIC_NVCC and MOSAIC_CLANG can say where they are",
            );
        }
        all
    }

    fn nvrtc() -> Option<Self> {
        let usual = [
            "libnvrtc.so.13",
            "libnvrtc.so.12",
            "/usr/local/cuda/lib64/libnvrtc.so",
        ];
        let names = std::env::var("MOSAIC_NVRTC")
            .map_or_else(|_| usual.map(String::from).to_vec(), |path| vec![path]);
        let library = Nvrtc::open(&names)?;
        let (mut major, mut minor) = (0, 0);
        // SAFETY: both are places for a number.
        unsafe { (library.nvrtcVersion)(&mut major, &mut minor) };
        Some(Self {
            kind: Kind::Nvrtc(library),
            name: format!("NVRTC {major}.{minor}"),
        })
    }

    fn nvcc() -> Option<Self> {
        let usual = ["nvcc", "/usr/local/cuda/bin/nvcc"];
        let names = std::env::var("MOSAIC_NVCC")
            .map_or_else(|_| usual.map(String::from).to_vec(), |path| vec![path]);
        names.into_iter().find_map(|path| {
            let out = Command::new(&path).arg("--version").output().ok()?;
            let text = String::from_utf8_lossy(&out.stdout);
            let version = text.split("release ").nth(1)?.split(',').next()?;
            Some(Self {
                name: format!("nvcc {version}"),
                kind: Kind::Nvcc(path.into()),
            })
        })
    }

    fn clang() -> Option<Self> {
        let path = std::env::var("MOSAIC_CLANG").ok()?;
        let out = Command::new(&path).arg("--version").output();
        let text = out.expect("MOSAIC_CLANG is the path of one").stdout;
        let text = String::from_utf8_lossy(&text);
        let version = text.split("clang version ").nth(1)?.split_whitespace();
        Some(Self {
            name: format!("clang {}", version.take(1).collect::<String>()),
            kind: Kind::Clang(path.into()),
        })
    }

    /// Whether it has to be told for which card.
    fn is_program(&self) -> bool {
        !matches!(self.kind, Kind::Nvrtc(_))
    }

    /// Makes PTX, and gives what the compiler says as well.
    ///
    /// # Panics
    /// If it can't, with what it says.
    pub fn compile(&self, text: &str, options: &[&str]) -> (String, String) {
        let (ptx, log) = match &self.kind {
            Kind::Nvrtc(library) => library.compile(text, options),
            Kind::Nvcc(path) | Kind::Clang(path) => in_folder(|folder| {
                let (from, to) = (folder.join("kernel.cu"), folder.join("kernel.ptx"));
                std::fs::write(&from, text).expect("a file");
                let mut command = Command::new(path);
                if let Kind::Clang(_) = self.kind {
                    command.args(["-x", "cuda", "--cuda-device-only", "-S", "-O3", "-Wall"]);
                    command.args(options.iter().flat_map(|option| for_clang(option)));
                } else {
                    command.arg("-ptx").args(options);
                }
                let out = command.arg("-o").args([&to, &from]).output();
                let out = out.expect("it was there a moment ago");
                let log = [out.stderr, out.stdout]
                    .map(|text| String::from_utf8_lossy(&text).into_owned());
                (
                    std::fs::read_to_string(&to)
                        .ok()
                        .filter(|_| out.status.success()),
                    log.concat(),
                )
            }),
        };
        match ptx {
            Some(ptx) => (ptx, log),
            None => panic!("{} says\n{log}", self.name),
        }
    }
}

impl Nvrtc {
    /// PTX if it can, and what it says.
    fn compile(&self, text: &str, options: &[&str]) -> (Option<String>, String) {
        let zero = |text: &str| CString::new(text).expect("no zeros");
        let (text, options) = (
            zero(text),
            options.iter().map(|o| zero(o)).collect::<Vec<_>>(),
        );
        let options: Vec<_> = options.iter().map(|o| o.as_ptr()).collect();
        let mut program = null_mut();
        // SAFETY: texts end with a zero byte, and there are as many options as the number says.
        let done = unsafe {
            let made = (self.nvrtcCreateProgram)(
                &mut program,
                text.as_ptr(),
                c"kernel.cu".as_ptr(),
                0,
                null(),
                null(),
            );
            assert_eq!(made, 0, "NVRTC takes a text");
            (self.nvrtcCompileProgram)(program, options.len() as c_int, options.as_ptr())
        };
        type Size = unsafe extern "C" fn(Pointer, *mut usize) -> c_int;
        type Get = unsafe extern "C" fn(Pointer, *mut c_char) -> c_int;
        let read = |size: Size, get: Get| {
            let mut bytes = Vec::new();
            // SAFETY: there is room for what `size` says and a zero after it.
            unsafe {
                let mut count = 0;
                if size(program, &mut count) == 0 {
                    bytes.resize(count + 1, 0u8);
                    get(program, bytes.as_mut_ptr().cast());
                }
            }
            bytes.truncate(bytes.iter().position(|byte| *byte == 0).unwrap_or(0));
            String::from_utf8(bytes).expect("a text")
        };
        let log = read(self.nvrtcGetProgramLogSize, self.nvrtcGetProgramLog);
        let ptx = (done == 0).then(|| read(self.nvrtcGetPTXSize, self.nvrtcGetPTX));
        // SAFETY: nobody uses it any more.
        unsafe { (self.nvrtcDestroyProgram)(&mut program) };
        (ptx, log)
    }
}

/// Gives a new folder, which is gone afterwards.
fn in_folder<T>(use_it: impl FnOnce(&Path) -> T) -> T {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("mosaic-cuda-{}-{number}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("a folder");
    let result = use_it(&folder);
    // Nothing depends on it.
    let _ = std::fs::remove_dir_all(&folder);
    result
}

/// A program may have things that it doesn't use, and compare a number without a sign with 0. Compilers say so, and nothing else.
const QUIET: &[&str] = &["-diag-suppress=177,186,550"];

/// A card with a context of its own.
pub struct Card {
    driver: Driver,
    context: Pointer,
    /// What compilers call its architecture.
    pub architecture: String,
}

/// What the driver says if there is no memory left.
const NO_MEMORY: c_int = 2;

/// Does something until there is memory for it, but not for more than some seconds: others use the card and the computer, too, and may have all of
/// it for a moment.
fn patiently(mut act: impl FnMut() -> c_int) -> c_int {
    for _ in 0..40 {
        match act() {
            NO_MEMORY => std::thread::sleep(std::time::Duration::from_millis(250)),
            result => return result,
        }
    }
    act()
}

impl Driver {
    fn check(&self, result: c_int) -> Result<(), String> {
        if result == 0 {
            return Ok(());
        }
        let mut name = null();
        // SAFETY: gives a text that stays, or leaves the pointer alone.
        let name = unsafe {
            (self.cuGetErrorName)(result, &mut name);
            if name.is_null() {
                c"unknown"
            } else {
                CStr::from_ptr(name)
            }
        };
        Err(format!("{} ({result})", name.to_string_lossy()))
    }
}

impl Card {
    /// The first card, if there is one. Says why not.
    pub fn new() -> Option<Self> {
        let Some(driver) = Driver::open(&["libcuda.so.1".into()]) else {
            left_out("there is no driver for CUDA");
            return None;
        };
        let mut name = [0u8; 128];
        let (mut context, mut version) = (null_mut(), 0);
        let (mut device, mut major, mut minor) = (0, 0, 0);
        // SAFETY: every pointer is to a place for one value, or for as many bytes as the number after it says.
        let found = unsafe {
            driver
                .check((driver.cuInit)(0))
                .and_then(|()| driver.check((driver.cuDriverGetVersion)(&mut version)))
                .and_then(|()| driver.check((driver.cuDeviceGet)(&mut device, 0)))
                .and_then(|()| {
                    driver.check((driver.cuDeviceGetName)(
                        name.as_mut_ptr().cast(),
                        128,
                        device,
                    ))
                })
                // The two parts of its architecture.
                .and_then(|()| driver.check((driver.cuDeviceGetAttribute)(&mut major, 75, device)))
                .and_then(|()| driver.check((driver.cuDeviceGetAttribute)(&mut minor, 76, device)))
                // This thread sleeps while the card works.
                .and_then(|()| {
                    driver.check(patiently(|| {
                        (driver.cuCtxCreate_v2)(&mut context, 4, device)
                    }))
                })
        };
        if let Err(problem) = found {
            left_out(format_args!("there is no card for CUDA: {problem}"));
            return None;
        }
        let name = CStr::from_bytes_until_nul(&name)
            .expect("a zero")
            .to_string_lossy();
        println!(
            "{name}, compute_{major}{minor}, a driver for CUDA {}.{}",
            version / 1000,
            version / 10 % 100
        );
        Some(Self {
            driver,
            context,
            architecture: format!("compute_{major}{minor}"),
        })
    }

    /// Compiles a text, and has the driver make programs for the card of it. `nvcc` and clang make PTX for this card, and NVRTC what it makes if
    /// nobody says for which one, which is for much older ones. Options in `more` take the place of those of [`CUDA_OPTIONS`] with the same name.
    pub fn compile(&self, compiler: &Compiler, text: &str, more: &[&str]) -> Program<'_> {
        let name = |option: &str| option.split('=').next().map(String::from);
        let from_outside = std::env::var("MOSAIC_CUDA_OPTIONS").unwrap_or_default();
        let own = format!("-arch={}", self.architecture);
        let own = compiler.is_program().then_some(own.as_str());
        let mut options = more.to_vec();
        options.extend(from_outside.split_whitespace());
        for usual in own.iter().chain(CUDA_OPTIONS).chain(QUIET) {
            if options.iter().all(|option| name(option) != name(usual)) {
                options.push(usual);
            }
        }
        let written = |name: &str, text: &str| {
            if let Ok(to) = std::env::var("MOSAIC_WRITE") {
                std::fs::write(format!("{to}/{name}"), text).expect("a folder");
            }
        };
        written("cuda.cu", text);
        let begin = std::time::Instant::now();
        let (ptx, log) = compiler.compile(text, &options);
        let compiled = begin.elapsed();
        written("cuda.ptx", &ptx);
        assert_eq!(log.trim(), "", "{}", compiler.name);
        let loaded = self
            .load(&ptx)
            .unwrap_or_else(|problem| panic!("{problem}"));
        println!(
            "{}: {} bytes of PTX in {compiled:.1?}, loaded in {:.1?}",
            compiler.name,
            ptx.len(),
            begin.elapsed() - compiled
        );
        loaded
    }

    /// Has the driver make a program of PTX. It refuses what a newer compiler has written, but only because of the version in the first line:
    /// these programs have nothing in them that is new.
    pub fn load(&self, ptx: &str) -> Result<Program<'_>, String> {
        let mut words = ptx
            .split_whitespace()
            .skip_while(|word| *word != ".version");
        let own = words.nth(1).unwrap_or_default();
        let mut loaded = self.load_as_it_is(ptx);
        let is_new = |loaded: &Result<_, String>| {
            let problem = loaded.as_ref().err();
            problem.is_some_and(|problem| problem.contains("UNSUPPORTED_PTX_VERSION"))
        };
        for older in ["9.0", "8.7", "7.0", "6.3"] {
            if is_new(&loaded) {
                let [from, to] = [own, older].map(|version| format!(".version {version}"));
                loaded = self.load_as_it_is(&ptx.replacen(&from, &to, 1));
            }
        }
        loaded
    }

    fn load_as_it_is(&self, ptx: &str) -> Result<Program<'_>, String> {
        let text = CString::new(ptx).map_err(|e| e.to_string())?;
        let mut log = vec![0u8; 16_384];
        // Where errors go, and how much room there is.
        let mut options = [5, 6];
        let mut values = [log.as_mut_ptr().cast::<c_void>(), log.len() as Pointer];
        let mut module = null_mut();
        // SAFETY: the text ends with a zero byte, and there are two options with their values. Numbers are given in place of pointers.
        let loaded = patiently(|| unsafe {
            (self.driver.cuModuleLoadDataEx)(
                &mut module,
                text.as_ptr().cast(),
                2,
                options.as_mut_ptr(),
                values.as_mut_ptr(),
            )
        });
        log[16_383] = 0;
        self.driver.check(loaded).map_err(|e| {
            format!(
                "{e}: {}",
                CStr::from_bytes_until_nul(&log)
                    .expect("a zero")
                    .to_string_lossy()
            )
        })?;
        Ok(Program { card: self, module })
    }

    /// Room for so many words. It is freed with the context.
    fn room(&self, words: usize) -> Result<Address, String> {
        let mut address = 0;
        let bytes = words.max(1) * 4;
        // SAFETY: a place for an address.
        let made = patiently(|| unsafe { (self.driver.cuMemAlloc_v2)(&mut address, bytes) });
        self.driver.check(made)?;
        Ok(address)
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        if !self.context.is_null() {
            // SAFETY: programs borrow the card, so nothing uses the context any more.
            unsafe { (self.driver.cuCtxDestroy_v2)(self.context) };
        }
    }
}

/// Functions that are ready to run.
pub struct Program<'a> {
    card: &'a Card,
    module: Pointer,
}

impl Program<'_> {
    /// Runs a function for `count` items in groups of `group`, and gives the words of each [`Given::Room`].
    ///
    /// # Panics
    /// If the driver says that something is wrong.
    pub fn run(&self, name: &str, count: usize, group: usize, given: &[Given]) -> Vec<Vec<u32>> {
        let done = self.start(name, count, group, given, 1);
        done.unwrap_or_else(|problem| panic!("{name}: {problem}")).0
    }

    /// Runs it so many times, with pauses for others, and gives the shortest time in seconds by the clock of the card.
    ///
    /// # Panics
    /// If the driver says that something is wrong.
    pub fn time(
        &self,
        name: &str,
        count: usize,
        group: usize,
        given: &[Given],
        times: usize,
    ) -> f64 {
        let done = self.start(name, count, group, given, times);
        done.unwrap_or_else(|problem| panic!("{name}: {problem}")).1
    }

    fn start(
        &self,
        name: &str,
        count: usize,
        group: usize,
        given: &[Given],
        times: usize,
    ) -> Result<(Vec<Vec<u32>>, f64), String> {
        let (card, driver) = (self.card, self.card.driver);
        let mut function = null_mut();
        let name = CString::new(name).map_err(|e| e.to_string())?;
        // SAFETY: the name ends with a zero byte.
        driver.check(unsafe {
            (driver.cuModuleGetFunction)(&mut function, self.module, name.as_ptr())
        })?;
        let mut addresses = Vec::new();
        for given in given {
            let words = match given {
                Given::Words(words) => words.to_vec(),
                Given::Room(count, value) => vec![*value; *count],
                Given::Value(_) => continue,
            };
            let address = card.room(words.len())?;
            // SAFETY: there is room for all of them.
            driver.check(unsafe {
                (driver.cuMemcpyHtoD_v2)(address, words.as_ptr().cast(), words.len() * 4)
            })?;
            addresses.push(address);
        }
        let mut next = addresses.iter();
        let mut values: Vec<Pointer> = given
            .iter()
            .map(|given| match given {
                Given::Value(words) => words.as_ptr().cast_mut().cast(),
                _ => std::ptr::from_ref(next.next().expect("one for each"))
                    .cast_mut()
                    .cast(),
            })
            .collect();
        let (groups, group) = (count.div_ceil(group) as c_uint, group as c_uint);
        let mut events = [null_mut(); 2];
        for event in &mut events {
            // SAFETY: a place for an event.
            driver.check(unsafe { (driver.cuEventCreate)(event, 0) })?;
        }
        let mut shortest = f64::MAX;
        for turn in 0..times {
            if turn > 0 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            // SAFETY: the caller gives what the function takes. The values are copied before `cuLaunchKernel` returns.
            let started = patiently(|| unsafe {
                (driver.cuEventRecord)(events[0], null_mut());
                (driver.cuLaunchKernel)(
                    function,
                    groups,
                    1,
                    1,
                    group,
                    1,
                    1,
                    0,
                    null_mut(),
                    values.as_mut_ptr(),
                    null_mut(),
                )
            });
            driver.check(started)?;
            let mut took = 0f32;
            // SAFETY: waits for all that was started, so both events have happened.
            unsafe {
                driver.check((driver.cuEventRecord)(events[1], null_mut()))?;
                driver.check((driver.cuCtxSynchronize)())?;
                driver.check((driver.cuEventElapsedTime)(&mut took, events[0], events[1]))?;
            }
            shortest = shortest.min(f64::from(took) / 1000.0);
        }
        for event in events {
            // SAFETY: nothing uses it any more.
            driver.check(unsafe { (driver.cuEventDestroy_v2)(event) })?;
        }
        let mut results = Vec::new();
        let mut next = addresses.iter();
        for given in given {
            if let Given::Value(_) = given {
                continue;
            }
            let address = *next.next().expect("one for each");
            if let Given::Room(count, _) = given {
                let mut words = vec![0; *count];
                // SAFETY: both have so many words.
                driver.check(unsafe {
                    (driver.cuMemcpyDtoH_v2)(words.as_mut_ptr().cast(), address, count * 4)
                })?;
                results.push(words);
            }
            // SAFETY: nothing uses it any more.
            driver.check(unsafe { (driver.cuMemFree_v2)(address) })?;
        }
        Ok((results, shortest))
    }
}

impl Drop for Program<'_> {
    fn drop(&mut self) {
        // SAFETY: nothing of it runs, because `start` waits.
        unsafe { (self.card.driver.cuModuleUnload)(self.module) };
    }
}
