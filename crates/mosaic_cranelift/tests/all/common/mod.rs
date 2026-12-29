//! Runs functions as machine code in this process, and as the interpreter does it.

pub mod interp;
#[allow(dead_code)]
#[path = "../../../../mosaic_c/tests/common/parts.rs"]
pub mod parts;
pub mod read;
#[allow(dead_code)]
#[path = "../../../../mosaic_c/tests/common/show.rs"]
pub mod show;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{CString, c_char, c_int, c_void};
use std::panic::resume_unwind;
use std::sync::{Mutex, PoisonError};

use mosaic_base::{IndexVec, SourceMap, Span};
use mosaic_c::{Cx, Options, Target};
use mosaic_cranelift::{Code, in_memory};
use mosaic_ir::{Expr, ExprKind, Func, FuncBody, FuncId, Program, Stmt, StmtKind, TypeTable};
use mosaic_low::form::{Module, Num};
use mosaic_low::layout::Types;

/// How a function ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum End {
    /// With this value.
    Value(String),
    /// With a stop: its code, line and message.
    Stop {
        code: String,
        line: u32,
        message: String,
    },
    /// Something is wrong that no program can do.
    Broken(String),
}

/// What a function did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Ran {
    pub printed: Vec<String>,
    pub end: End,
}

/// Stops that the core in C describes with other words than the interpreter. This list only gets shorter.
const OTHER_WORDS: [&str; 4] = [
    "float.digits",
    "float.to_int",
    "int.divide_by_zero",
    "int.shift",
];

impl Ran {
    /// Whether machine code did the same as the interpreter: the value, what was printed, and the code, line and message of a stop.
    pub fn agrees(&self, right: &Self) -> bool {
        let mut right = right.clone();
        if let (
            End::Stop { message, .. },
            End::Stop {
                code,
                message: right_message,
                ..
            },
        ) = (&self.end, &mut right.end)
            && OTHER_WORDS.contains(&code.as_str())
        {
            right_message.clone_from(message);
        }
        *self == right
    }
}

/// What a set of functions did, and what can't be compiled yet.
#[derive(Default)]
pub struct Count {
    /// How many calls were compared.
    pub calls: usize,
    /// The functions that were compared.
    pub functions: BTreeSet<String>,
    /// What is missing, and the functions that need it.
    pub missing: BTreeMap<String, BTreeSet<String>>,
    /// Those that were only compiled: no value can be made for a parameter, or the interpreter takes too long.
    pub compiled: BTreeSet<String>,
    /// What went wrong in each function, for one call of it.
    pub wrong: BTreeMap<String, String>,
}

impl Count {
    pub fn add(&mut self, other: Self) {
        self.calls += other.calls;
        self.functions.extend(other.functions);
        self.compiled.extend(other.compiled);
        for (what, functions) in other.missing {
            self.missing.entry(what).or_default().extend(functions);
        }
        self.wrong.extend(other.wrong);
    }

    /// Says what was compared, and what can't be. Panics when something is wrong.
    pub fn tell(&self) {
        let missing: BTreeSet<&String> = self.missing.values().flatten().collect();
        println!(
            "{} calls of {} functions agree, {} functions can't be compiled yet",
            self.calls,
            self.functions.len(),
            missing.len()
        );
        for (what, functions) in &self.missing {
            let some: Vec<&str> = functions.iter().take(4).map(String::as_str).collect();
            println!(
                "  {}: {} functions, such as {}",
                what,
                functions.len(),
                some.join(", ")
            );
        }
        let compiled: Vec<&str> = (self.compiled.iter())
            .filter(|name| !self.functions.contains(*name) && !missing.contains(name))
            .map(String::as_str)
            .collect();
        if !compiled.is_empty() {
            println!(
                "  compiled, but not compared, for want of a value or of time: {} functions, such as {}",
                compiled.len(),
                compiled[..compiled.len().min(4)].join(", ")
            );
        }
        let wrong: Vec<&str> = self.wrong.values().map(String::as_str).collect();
        assert!(
            wrong.is_empty(),
            "{} functions are wrong\n\n{}",
            wrong.len(),
            wrong.join("\n\n")
        );
    }
}

/// A number from the environment.
pub fn setting(name: &str, otherwise: usize) -> usize {
    std::env::var(name)
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(otherwise)
}

#[repr(C)]
struct Text {
    text: *const u8,
    bytes: usize,
}
impl Text {
    fn bytes(&self) -> &[u8] {
        if self.bytes == 0 {
            return &[];
        }
        // SAFETY: it is what the core just wrote.
        unsafe { std::slice::from_raw_parts(self.text, self.bytes) }
    }
    fn read(&self) -> String {
        String::from_utf8_lossy(self.bytes()).into_owned()
    }
    /// Several texts, each with its length in front.
    fn read_all(&self) -> Vec<String> {
        let (mut all, mut rest) = (Vec::new(), self.bytes());
        while let Some((length, more)) = rest.split_first_chunk() {
            let (text, more) = more.split_at(usize::from_ne_bytes(*length));
            all.push(String::from_utf8_lossy(text).into_owned());
            rest = more;
        }
        all
    }
}
#[repr(C)]
struct Stopped {
    code: Text,
    message: Text,
    file: u32,
    line: u32,
}

#[link(name = "mosaic_stand_in", kind = "static")]
unsafe extern "C" {
    fn stand_in_call(code: *const u8, how: c_int, out: *mut c_void, name: *const c_char) -> bool;
    fn stand_in_stop() -> *const Stopped;
    fn stand_in_printed() -> Text;
    fn stand_in_blocks() -> i64;
    fn stand_in_quiet();
}

/// The core counts blocks and says where it stopped in variables, so only one program can run at a time.
static ONE: Mutex<()> = Mutex::new(());

/// Runs functions without parameters. Those that can't be compiled yet say why.
/// Compiles functions that aren't compared, and says what is missing for each.
pub fn compile(
    program: &Program,
    sources: &SourceMap,
    funcs: &[FuncId],
) -> BTreeMap<FuncId, String> {
    mosaic_low::with_stack(|| {
        let mut options = Options::develop(Target::host());
        options.exports = funcs.iter().copied().collect();
        let cx = Cx::new(program, sources, &options);
        let (module, missing) = mosaic_low::lower(&cx, funcs);
        let wrong = mosaic_low::check(&module);
        assert!(
            wrong.is_empty(),
            "the lowering made {} mistakes",
            wrong.len()
        );
        in_memory(&module).unwrap_or_else(|error| panic!("{error}"));
        missing.into_iter().map(|m| (m.func, m.what)).collect()
    })
}

pub fn run(program: &Program, sources: &SourceMap, funcs: &[FuncId]) -> Vec<Result<Ran, String>> {
    mosaic_low::with_stack(|| run_here(program, sources, funcs))
}

fn run_here(program: &Program, sources: &SourceMap, funcs: &[FuncId]) -> Vec<Result<Ran, String>> {
    let mut program = program.clone();
    // The second one is the same, but the program itself takes its result apart: so what is left then was forgotten.
    let twins: Vec<FuncId> = funcs
        .iter()
        .map(|func| without_result(&mut program, *func))
        .collect();
    let mut options = Options::develop(Target::host());
    options.exports = funcs.iter().chain(&twins).copied().collect();
    let cx = Cx::new(&program, sources, &options);
    let wanted: Vec<FuncId> = options.exports.to_vec();
    let (module, missing) = mosaic_low::lower(&cx, &wanted);
    show_low(&module);
    let wrong = mosaic_low::check(&module);
    if let Some(first) = wrong.first() {
        panic!(
            "the lowering made {} mistakes, for example {first}",
            wrong.len()
        );
    }
    let missing: BTreeMap<FuncId, String> = missing.into_iter().map(|m| (m.func, m.what)).collect();
    let code = in_memory(&module).unwrap_or_else(|error| panic!("{error}"));
    let types = Types::new(&cx);
    let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
    let call = |func: FuncId, show: bool| {
        let ret = program.funcs[func].ret;
        // Room for a result that is no number.
        let mut room = vec![0u64; (types.size(ret).0 as usize).div_ceil(8) + 1];
        let finished = call(&code, &module, func, room.as_mut_ptr().cast());
        // SAFETY: nothing else runs.
        let (printed, stop) = unsafe { (stand_in_printed().read_all(), &*stand_in_stop()) };
        let end = if !finished {
            End::Stop {
                code: stop.code.read(),
                line: stop.line,
                message: stop.message.read(),
            }
        } else if show {
            // SAFETY: the function wrote its result there.
            End::Value(unsafe { read::read(&types, ret, room.as_ptr().cast()) })
        } else {
            End::Value(String::new())
        };
        Ran { printed, end }
    };
    let mut all = Vec::new();
    for (func, twin) in funcs.iter().zip(&twins) {
        if let Some(what) = missing.get(func).or_else(|| missing.get(twin)) {
            all.push(Err(what.clone()));
            continue;
        }
        let mut ran = call(*func, true);
        // Constants are computed once and stay.
        _ = call(*twin, false);
        // SAFETY: nothing else runs.
        let before = unsafe { stand_in_blocks() };
        let again = call(*twin, false);
        // SAFETY: nothing else runs.
        let left = unsafe { stand_in_blocks() } - before;
        if left != 0 && matches!(ran.end, End::Value(_)) {
            ran.end = End::Broken(format!("{left} blocks are left"));
        } else if again.printed != ran.printed {
            ran.end = End::Broken(format!("the third time it printed {:?}", again.printed));
        }
        all.push(Ok(ran));
    }
    all
}

/// Runs `work` where the stack ends as far behind `mos_stack_end` as in a program with a window, so that who goes too deep is found out.
fn on_small_stack<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    // What `stand_in.c` allows, the room that `mosaic_rt` leaves, and a little for the calls before.
    let size = 4_000_000 + (256 << 10) + (16 << 10);
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(size);
        let thread = thread.spawn_scoped(scope, work).expect("a thread");
        thread.join().unwrap_or_else(|panic| resume_unwind(panic))
    })
}

/// Writes the low form to a file, if the environment asks for it.
pub fn show_low(module: &Module) {
    if let Some(path) = std::env::var_os("MOSAIC_LOW") {
        std::fs::write(path, module.to_string()).expect("a place for the low form");
    }
}

/// Calls a function without parameters, and says whether it came back. `out` has room for its result.
pub fn call(code: &Code, module: &Module, func: FuncId, out: *mut c_void) -> bool {
    let id = module.of[&func];
    let func = &module.funcs[id];
    let name = CString::new(func.name.as_str()).expect("a name");
    let how = match func.sign.result.map(|pass| pass.num) {
        None if func.sign.params.is_empty() => 0,
        None => 1,
        Some(Num::I8) => 2,
        Some(Num::I16) => 3,
        Some(Num::I32) => 4,
        Some(Num::I64 | Num::Ptr) => 5,
        Some(Num::F32) => 6,
        Some(Num::F64) => 7,
    };
    let (code, out) = (code.function(id) as usize, out as usize);
    on_small_stack(|| {
        let (code, out) = (code as *const u8, out as *mut c_void);
        // SAFETY: the function has no parameters except for the address of its result, and `how` says what it gives.
        unsafe { stand_in_call(code, how, out, name.as_ptr()) }
    })
}

/// From now on, memory that is given back isn't overwritten, because that takes time.
pub fn quiet() {
    // SAFETY: it only sets a number.
    unsafe { stand_in_quiet() }
}

/// A function with the same work and no result.
fn without_result(program: &mut Program, func: FuncId) -> FuncId {
    let span = Span::default();
    let of = &program.funcs[func];
    let call = Expr::new(ExprKind::Call(func, Vec::new(), Vec::new()), of.ret, span);
    let stmt = Stmt {
        kind: StmtKind::Expr(call),
        span,
    };
    let body = Expr::new(ExprKind::Block(vec![stmt], None), TypeTable::VOID, span);
    let twin = Func {
        name: format!("{}_again", of.name).as_str().into(),
        params: 0,
        locals: IndexVec::new(),
        defaults: Vec::new(),
        body: FuncBody::Expr(body),
        ret: TypeTable::VOID,
        ..of.clone()
    };
    program.funcs.push(twin)
}
