# Machine code without C

[native.md](native.md#later-without-c) says that two generators will write machine code themselves: **Cranelift** for programs in development, and **LLVM** for programs to ship. This document says how, and what comes first. It is built beside everything else, with less weight. `mosaic_c` stays the way to ship native programs until something here is better.

```
                                     ┌─▶ mosaic_cranelift ─▶ memory of a running program, or an object file
IR after mono and opt ─▶ mosaic_low ─┤
          │                          └─▶ mosaic_llvm ─▶ text for LLVM ─▶ an object file
          └─▶ mosaic_c ─▶ C
```

| Question | Decision | Why |
| --- | --- | --- |
| [The form in between](#1-the-form-in-between) | A new crate, `mosaic_low`. Statements in blocks and loops, each doing one thing, with every owner, check and address written out | Both generators only translate it, so they can't differ in what a program means |
| How it stays the same as `mosaic_c` | It reads what `mosaic_c` finds out about a program (`Cx`), and has the same few rules for owners. Later these files move to `mosaic_low`, one after the other | Nobody has to stop for it, and the tests see a difference |
| [Cranelift](#2-cranelift) | Whole programs in memory, in a process of their own, for `mosaic run --fast`. The interpreter stays the default | 2.5 to 20 times faster than the interpreter for code that computes. It costs 0.17 s for 1,000 lines on one core, and [the next step](#6-steps) makes that shorter |
| [The core](#3-the-core) | Its C stays. What is only in headers gets functions that can be called, in two new C files | Generators write only what is hot: numbers, counting, and the short paths of lists |
| [LLVM](#4-llvm) | Last. Text, given to a fetched LLVM of 26 MB | It isn't faster than C through clang. It is for computers without a C compiler |
| [The first step](#6-steps) | Functions with numbers, loops and calls, in memory | Small, and compared with the interpreter from the first day |

## What was tried

Small programs outside of the repository, on Linux with x86-64, with Cranelift 0.138.2 and LLVM 18. The machine was busy, so all times are the time that the program worked, the smallest of several runs. Read them as "about". The functions are those of [`bench.rs`](../../crates/mosaic_interp/examples/bench.rs) of the interpreter, written by hand against Cranelift's library, with the same checks, the same calls of the real core and the same places in messages as `mosaic_c` writes. All ways gave the same results. What `mosaic_low` and `mosaic_cranelift` make of the same functions today is [below](#how-fast-it-is).

**How fast programs are**, in milliseconds:

| | Interpreter | TinyCC | Cranelift, by hand | clang `-O1` | clang `-O2` |
| --- | --: | --: | --: | --: | --: |
| `collatz`: divisions, a loop in a loop | 181 | 90 | 32 | 20 | 22 |
| `mix`: `%` and bits | 262 | 178 | 99 | 91 | 92 |
| `fib(32)`: calls | 170 | 34 | 13 | 14 | 9 |
| `waves`: `float` | 143 | 77 | 39 | 38 | 42 |
| `sieve`: a list that grows, then changes | 648 | 155 | 51 | 47 | 46 |
| `bodies`: structs in a list | 29 | 27 | 5.4 | 2.7 | 2.2 |
| `words`: short texts, searched and joined | 156 | | | | 21 |
| 500,000 times `"$i left"` | | 20 | 12 | 11 | 11 |

The interpreter is a released one, without link-time optimization. One of some hours earlier, built with `opt-level = 1` as in our tests, took 2.7 to 36 times longer. So compare only with a released one.

So Cranelift is 2.5 to 13 times faster than the interpreter, and as fast as clang `-O2` or up to 3.3 times slower. The interpreter is good: TinyCC's code is only 1.1 to 5 times faster than it.

**What checks cost.** Without any check for overflow, `collatz` and `mix` take 32 and 91 ms instead of 32 and 99. Two ways of checking were tried: asking the processor (`sadd_overflow`, then a branch), and computing with 64 bits. On x86-64 neither is always better: with 64 bits, `collatz` takes 27 ms instead of 32 and `sieve` 58 instead of 51. The first is smaller, one `add` and one `jo`, and it is the only one for `int64`.

**A call into C** takes 1.5 ns: 10 million calls of a function that adds 1 took 15.6 ms.

**How fast Cranelift is.** Functions of 20 and 100 statements, 20,000 statements in all, on one core:

| Settings | Milliseconds | Code |
| --- | --: | --: |
| `opt_level=none`, `single_pass` | 121 to 133 | 1,220 KB |
| `opt_level=none`, `backtracking` | 227 to 290 | 550 KB |
| `opt_level=speed`, `backtracking` | 264 to 410 | 515 KB |

That is 250 to 470 of its instructions in a millisecond. One function with 10,000 statements takes 0.1 s and one with 40,000 takes 0.6 s, so large functions are no problem. With `single_pass` the first of them takes 0.8 s, so it is. Making memory executable, with all addresses filled in, takes 1 to 2 ms for 500 KB. Starting takes 0.1 ms.

**What that means for real programs.** Two C files that `mosaic_c` made, measured with clang and by counting instructions. Views in C were being written at that moment, so in the first file a few calls had to be corrected by hand before clang took it.

| | `todo`, a window with controls | The functions of the library's tests |
| --- | --: | --: |
| Lines of C | 4,085 | 11,525 |
| Instructions for LLVM, after inlining | 10,900 | 47,100 |
| clang, only reading the C | 0.10 s | 0.29 s |
| clang `-O0` | 0.18 s | 0.84 s |
| clang `-O2` | 1.33 s | 7.8 s |
| Cranelift, **estimated** from the instructions | 25 to 45 ms | 100 to 190 ms |

**Object files.** The same functions for Linux (x86-64, and arm64 in qemu) and Windows (x86-64, in wine) were linked with the core, and gave the results of the C version, with the same messages when they stopped. Files for macOS and iOS were written, but not run: there was no Mac. Two things came out:

- On Windows, a stop deep inside of recursion never came back. `longjmp` there walks through all functions on the stack, and needs a table for each, which `cranelift-object` doesn't write. When `setjmp` is told not to walk (`_setjmp(buffer, NULL)`), it works.
- `cranelift-object` can't write addresses for Windows on arm64.

**LLVM.** See [section 4](#4-llvm).

## 1 The form in between

The IR says what a program means. C, Cranelift and LLVM need to know how it is done: which bytes, in which order, who frees what. `mosaic_c` decides this while it writes text. `mosaic_low` decides it and writes it down as data. We call that the **low form** of a program.

It is made from the IR after `mono` and `opt`, for one target. `opt` has already put closures into the functions that call them, and `list.map` and its relatives are loops by then, because they are written in Mosaic.

### What is decided in it

| | How it looks in the low form |
| --- | --- |
| **Layout** | Every struct, tuple, enum, optional, closure, task and component is a list of parts with offsets, by the rules of C. Loads and stores use offsets |
| **Values** | A number, `bool`, `char`, pointer or an enum without payloads is a variable. Everything larger has a place on the stack or in a block, and is used by its address |
| **Who owns what** | A variable `owns` what it holds or doesn't. `give` hands it on, `keep` makes one more owner, `release` ends one. See [owners](#owners-inside-of-a-function) |
| **Owners inside of values** | Each type with counted parts has functions `keep`, `drop`, `same`, `equal`, `hash` and so on, as far as somebody needs them. They are functions in the low form, too |
| **Order** | The order of the statements. Each does one thing, so there is nothing left to choose |
| **Checks** | Written out: a comparison, and a call of the core that never returns, with the place in the source. A check that a proof or a range makes needless isn't there |
| **Loops and `match`** | Loops, blocks, `if` and `switch` that can be left. No jumps to anywhere |
| **Closures that are left** | A block with a pointer to a function and what it captured, or the same on the stack if nobody keeps it |
| **Async functions** | `wait` in the middle of a function. A pass turns them into [a struct and three functions](#async-functions) |
| **Components** | Frames are structs. `new`, `show`, `update`, `remove`, `drop` and handlers are functions. Kinds, styles and the description of the app are data |

**Why blocks and loops, and not a graph.** LLVM and Cranelift make a graph from this in one walk, and `cranelift-frontend` finds by itself which value a variable has where. C and WebAssembly can't be made from a graph without work. The IR has the blocks anyway.

**Why no second language with its own evaluator.** Running the low form for tests would need memory, the core and foreign calls: a third runtime. The two generators run it, and that is what gets tested.

### Its types

```rust
/// A program for one target.
pub struct Module {
    pub target: Target,
    pub layouts: IndexVec<LayoutId, Layout>,
    pub data: IndexVec<DataId, Data>,
    pub funcs: IndexVec<FnId, Func>,
    /// Where the functions of the IR are. The others are made here: `drop` of a type, a lambda, the parts of an async function.
    pub of: HashMap<mosaic_ir::FuncId, FnId>,
}

/// Where the parts of a value are in memory.
pub struct Layout { pub name: Symbol, pub size: u32, pub align: u32, pub parts: Vec<(Symbol, u32, Ty)> }

/// Literals, `mos_type`s, `mos_kind`s, styles, `mos_app`: bytes, with addresses at some places in them. A constant that is
/// computed when it is first read `can_change`: room for the value, and a `bool` that says whether it is there.
pub struct Data { pub name: Symbol, pub align: u32, pub bytes: Vec<u8>, pub addresses: Vec<(u32, Name)>, pub can_change: bool }

pub enum Ty {
    /// In a register.
    Num(Num),
    /// The address of such a value, in a register. Parameters that are given as a pointer have this type.
    At(LayoutId),
    /// A piece of the stack for this many of them in a row. It is used by its address.
    In(LayoutId, u32),
}
/// `bool` is an `I8` with 0 or 1.
pub enum Num { I8, I16, I32, I64, F32, F64, Ptr }

/// What a function takes and gives.
pub struct Sign { pub params: Vec<Pass>, pub result: Option<Pass> }
/// `signed` says how an integer below 32 bits becomes one of 32 bits. `owner`: an owner goes along.
pub struct Pass { pub num: Num, pub signed: bool, pub owner: bool }

pub struct Func {
    /// No other function has it, and it stays the same when something else changes.
    pub name: Symbol,
    pub sign: Sign,
    /// The parameters come first.
    pub vars: IndexVec<VarId, Var>,
    /// Something outside of the module calls it by its name.
    pub is_public: bool,
    pub body: Vec<Stmt>,
}

pub struct Var {
    pub name: Option<Symbol>,
    pub ty: Ty,
    /// `Num`: it holds an owner of a block. `At` and `In`: the owners in that value are here.
    /// Either way they are given away or released on every path.
    pub owns: bool,
}

/// `at` is the place in the source, as `mos_at`.
pub struct Stmt { pub at: u32, pub kind: StmtKind }

pub enum StmtKind {
    Set(VarId, Op),
    Store(Num, Place, Arg),
    /// The bytes of a value, from one place to another. No owner changes.
    Copy { to: Place, from: Place, of: LayoutId },
    /// From here on, the variable has the owners of what it holds, or has none. Both write no code.
    Full(VarId),
    Empty(VarId),
    Call(Call),
    /// Stops the program if `when` is 1, or always. `how` is a function of the core that never returns.
    Stop { when: Option<Arg>, how: Call },
    /// Ends an owner. `free` is called if it was the last one: `mos_list_free(xs, type)`, `mos_free(block, size)`.
    Release { block: VarId, may_be_null: bool, free: Call },
    If(Arg, Vec<Stmt>, Vec<Stmt>),
    Switch(Arg, Num, Vec<(Vec<i64>, Vec<Stmt>)>, Vec<Stmt>),
    /// `next` runs after each round, also after `Continue`.
    Loop { body: Vec<Stmt>, next: Vec<Stmt> },
    /// Statements of which `Leave` can skip the rest.
    Block(Vec<Stmt>),
    /// Leaves a loop or block: 0 is the innermost. `If` and `Switch` don't count.
    Leave(u32),
    /// Starts the next round of a loop, counted in the same way.
    Continue(u32),
    Return(Option<Arg>),
}

pub enum Op {
    Is(Arg),
    Address(Place),
    /// Into a variable that owns: the owner comes along, and the place has none any more.
    Load(Num, Place),
    Unary(Unary, Num, Arg),
    /// Never stops: numbers wrap, and what divides was checked.
    Binary(Binary, Num, Arg, Arg),
    /// The exact result, or the program stops with `int.overflow`.
    Checked(Checked, IntTy, Arg, Arg),
    Compare(Compare, Num, Arg, Arg),
    /// Not for owners.
    Choose(Arg, Arg, Arg),
    /// From the first type to the second.
    Convert(Convert, Num, Num, Arg),
    /// One more owner of the same block.
    Keep { block: Arg, may_be_null: bool },
    Call(Call),
    /// An address in the frame of this function, to compare with `mos_stack_end`.
    Frame,
}

pub struct Call { pub to: Callee, pub args: Vec<Arg> }
/// `Core` has a case for each function and variable in the table of `mosaic_low::core`.
pub enum Callee { Func(FnId), Core(Core), Value(Arg, Sign) }
/// Something with an address.
pub enum Name { Func(FnId), Data(DataId), Core(Core) }

/// Constants have the type that is wanted where they stand.
pub enum Arg {
    /// Of a piece of the stack, the address.
    Var(VarId),
    /// The owner goes along. The variable has nothing afterwards.
    Give(VarId),
    /// The address of a piece that the call fills. It is full afterwards.
    Out(VarId),
    Int(i64),
    Float(f64),
    Of(Name),
    /// The place of this statement, as `mos_at`.
    Here,
}
/// `base + at`, and `+ index * size`. The index is an `I32` that isn't negative.
pub struct Place { pub base: Arg, pub at: i32, pub index: Option<(Arg, u32)> }

/// Of floats.
pub enum Unary { Negate, Sqrt, Floor }
pub enum Binary {
    Add, Sub, Mul, Divide, DivideUnsigned, Rest, RestUnsigned,
    And, Or, Xor, ShiftLeft, ShiftRight, ShiftRightUnsigned,
}
pub enum Checked { Add, Sub, Mul }
/// With a NaN, only `NotEqual` is true.
pub enum Compare { Equal, NotEqual, Less, LessUnsigned, AtMost, AtMostUnsigned }
/// Integers: wider by sign, wider with zeros, narrower. From integers to floats. Between the two floats.
pub enum Convert { Signed, Unsigned, Cut, FromSigned, FromUnsigned, Float }
```

[Async functions](#async-functions) and [foreign functions](#5-everything-else) add a few more when they are built. For the first:

```rust
// StmtKind
    /// `await`: starts a call. It gives null when it is done and `out` is full, or a task that fills `out` later.
    Start { call: Call, out: Option<VarId>, bit: u32 },
    /// The function goes on here when the calls with these bits are done. `cancel` runs instead when nobody wants its result.
    Wait { bits: u32, cancel: Vec<Stmt> },
    /// The end of a `mount` with `defer`s in its outermost block. They are in `cancel`, which runs when the instance is removed.
    Rest { cancel: Vec<Stmt> },
    /// Made by the pass for async functions. The function begins with a jump to the point whose number is in the task.
    Point(u32),
// Op
    /// In `cancel`: whether the result of a call that was started is in this variable.
    Arrived(VarId),
```

And for the second, `Callee::Foreign(Symbol, Sign)`: a function in the C file that `mosaic_c` writes for a library.

What the types can't say:

- **Larger results.** A result that isn't a `Num` is written to where the first parameter points. No argument of the call may point into that place: `p = turned(p)` writes to another piece, which is then copied.
- **What is static** may be given where an owner is wanted, though no variable has one: a literal, an empty list. Its count never changes.
- **Values that are given by address.** Their memory stays the caller's. A lent one isn't changed. One that is given with its owners may be changed by the callee, and the caller doesn't read it again.
- **Numbers that a call changes** (`mutating`, `mos_str_extend`) are in registers all the same. They are stored into a piece before the call and loaded again after it. (Every `Num` has a layout, too, for this.)
- **Small integers.** Whoever passes an integer below 32 bits, as an argument or as a result, makes it 32 bits wide by the sign in `Pass`, because clang's code for x86-64 and for Apple's arm64 reads all 32 bits. This was tried: without it, the C function `b ? x : y`, called with `false`, gave `x`.
- **Dividing.** The lowering puts the stops before it: for 0, and for the smallest number by -1. `Rest` of these two is 0.
- **From floats to integers** go functions of the core, since they check the range and can stop.
- **`Keep` and `Release`** are `mos_keep` and `mos_left` of `base.h`, written out. So a block that is static is never counted.
- **Pieces of the stack** are used again when the block that they belong to has ended. Cranelift gives each its own place, so the frame of a large function would grow with every text that it builds.

### How it is printed

```mosaic
struct Todo { text: string  done: bool }

func add(todos: List<Todo>, text: string) -> List<Todo> {
  var out = todos
  out.push(Todo(text: "${out.count + 1}. $text", done: false))
  return out
}
```

```
layout Todo  16 bytes, by 8
   0  text  ptr
   8  done  i8
data [text ". "]  15 bytes
data [Todo.type]  24 bytes  8: Todo.keep_all, 16: Todo.drop_all

public func f_add(todos.0: ptr owns, text.1: ptr) -> ptr owns
  t4: Todo on the stack
  t7: 3 mos_part on the stack
  t10: ptr on the stack
  out.3: ptr owns = give todos.0                             // 4
  t5: i32 = load out.3 + 4                                   // 5
  t6: i32 = checked add t5, 1
  t8: i64 = signed.i32 t6
  store.i32 t7 + 0, 1
  store.i64 t7 + 8, t8
  store.i32 t7 + 16, 0
  store.ptr t7 + 24, [text ". "]
  store.i32 t7 + 32, 0
  store.ptr t7 + 40, text.1
  t9: ptr owns = call mos_str_from(t7, 3)
  store.ptr t4 + 0, give t9
  store.i8 t4 + 8, 0
  full t4
  store.ptr t10 + 0, give out.3
  t11: ptr = load t10 + 0
  t12: ptr = t11
  t13: i32 = load t11 + 0
  t14: i32 = load t11 + 4
  t15: i32 = load t11 + 8
  t16: i8 = not_equal.i32 t13, 1
  t17: i8 = equal.i32 t14, t15
  t18: i8 = or t16, t17
  if t18
    t19: ptr owns = load t10 + 0
    t19: ptr owns = call mos_list_own(give t19, 1, [Todo.type])
    store.ptr t10 + 0, give t19
    t12: ptr = load t10 + 0
  t20: ptr = address t12 + 16 + t14 * 16
  copy Todo t20 + 0, t4 + 0
  empty t4
  t21: i32 = add t14, 1
  store.i32 t12 + 4, t21
  out.3: ptr owns = load t10 + 0
  return give out.3                                          // 6
```

Each variable has its number, because several can have the same name. Behind `//` is the line in the source, where it changes. The bytes of a new item are copied into the list, and its owners go along: `full` and `empty` say so.

An async function that waits in a loop, with a `defer`, as it will look before the pass:

```mosaic
for name in names {
  defer { print(name) }
  out += await title_of(name)
}
```

```
  loop
    t1: i8 = less_unsigned.i32 i, count
    unless t1
      leave 0
    name: ptr = load names + 16 + i * 8                      // lent: `names` doesn't change
    t2: ptr owns = keep name
    start got as 0 = call f_title_of(give t2)
    wait 0
      cancel
        t3: i8 = arrived got
        if t3
          release got by mosc_str_free(got)
        call mos_print(name)
        release out by mosc_str_free(out)
        release names by mos_list_free(names, [mos_str.type])
    store.i32 parts + 0, 0
    store.ptr parts + 8, got
    out: ptr owns = call mosc_str_extend(give out, parts, 1)
    release got by mosc_str_free(got)
    call mos_print(name)
  next
    i: i32 = add i, 1
```

A checked index looks like this:

```
    t1: i8 = at_most_unsigned.i32 count, i                   // also when `i` is negative
    stop if t1 mos_stop_index(i, count, here)
```

The text is for people, and for tests that keep an expected output. Nothing reads it back, so there is no parser.

### Owners inside of a function

`mosaic_c` decides these while it writes text (`code/value.rs`, `args.rs`, `branch.rs`), so the lowering has them a second time. They are few, and the hard questions have one answer for both: `mosaic_ir::uses`.

| A value is | when an owner is wanted | when somebody only looks at it |
| --- | --- | --- |
| **New**: the result of a call, something that was just built | `give` | It gets a variable that owns, which is released when the statement is done |
| **Lent**: a local, a field, an item, a capture, a lent parameter | `give` if it is a local that owns and `Uses::is_last` says yes. Else `keep` | As it is |
| **Without an owner**: numbers, `none`, literals | As it is | As it is |

- **Operands** are evaluated from left to right. If `Uses::changes` says that a later one changes what an earlier one reads, the earlier one goes into a variable of its own first: a number is copied, an owner kept. So `f(x, { x = 2; 1 })` gets the old `x`, and in `g(row.name, { row = other; 1 })` the name still exists.
- **Functions** take each parameter as `Cx::params` says. Function values are lent all of theirs, so a function that wants to be given one gets a small function in front of it that keeps it. A result always comes with its owner.
- **Function values** are a piece of the stack with lent captures if `Uses::outlives` says no. Else `mos_fn_new` moves the piece, with kept captures, into a block.
- **`let y = x.name`** and the names of a pattern only point to the value if `Uses::local(y).borrows`. Else they keep or copy it.
- **Taking a value apart** loads the owners of its parts into variables that own, releases the parts that nobody wants, and says `Empty`. Building stores the parts and says `Full`. A copy is `Copy`, a call of the type's `keep`, and `Full`. Where an optional is known to be `none`, `Empty` says so.
- **Changing** `a[i][j] = e` evaluates `i`, `j` and `e`, and then checks the indexes, from the outside in. `a[i][j] += e` also reads the old value, with these checks, before `e`. Then each list on the way gets one owner: `mos_list_own` for `a`; then the owner of `a[i]` is loaded out of its place into a variable, goes through `mos_list_own` too, and is stored back. The new value is in its place before the old one is released.
- **The end of a block** releases its variables and runs its `defer`s, the last first. `Return`, `Leave` and `Continue` do this for each block that they leave, after the result was computed. After a stop, nothing is released.
- **Branches.** If one gives a variable away and the other doesn't, the other releases it. A branch that ends in `Return`, `Continue` or `Stop` doesn't count. All ways out of a `Block` meet behind it, so each `Leave` is one of these branches. What it has to release is known only when the last one was lowered, and is put in its place then.
- **Loops.** A variable from outside has to be the same after each round as before the first. If it is empty then, because it was given away, the function is lowered again and `keep`s there instead. `mosaic_c` does the same (`Choices::no_move`). This is rare, and it ends, because the list of such variables only grows.

### What is checked

`mosaic_low::check(&module)` finds mistakes of the compiler. It runs in tests and in every debug build of `mosaic`, after the lowering and after each pass:

1. **Types.** Operands, parameters and results have the types that they need, and `Give` stands exactly where `Pass` says `owner`. A load or store stays inside of the layout that its address belongs to, where that is known.
2. **Variables** in registers are set before they are read, on every path.
3. **Blocks.** `Leave` and `Continue` name something that is there. Nothing follows a `Return`, `Leave`, `Continue`, or a `Stop` without a condition.
4. **Owners.** At each point, a variable that owns is full or empty. `Give`, `Release` and `Empty` need a full one, and setting it, `Out` and `Full` an empty one. Where two paths meet, both agree. At `Return` and at the end of `cancel`, all are empty. This finds leaks and double `free`s of variables while compiling, without running anything. In `cancel`, what a call fills is full only behind a question for `Arrived`.
5. **Waiting.** The address of a piece of the stack isn't read behind a `Wait` that comes after it, because the piece moves (see below).

Rule 4 believes `Full` and `Empty`. Whether all parts of a value were taken along, and what lies in blocks, such as cells of a component, it doesn't see. For that, tests count blocks with `MOS_COUNT_BLOCKS`: none may be left at the end.

### Async functions

The lowering writes `Start` and `Wait`, and what has to end in `cancel`, from the inside out: results that have arrived, variables, `defer`s. All else is made by a pass, which turns `f` into this, as `mosaic_c` does:

1. **The struct**: `mos_task`, the result, the function value that was called if it captured something, the parameters, and every variable that has a value before a `Wait` and is read behind it or in its `cancel`. What a call fills is always there. Other variables stay in registers.
2. **`f.run(task)`**, which gives 1 when it is done. `Start` calls, with the address of `out` as the last argument. If it gets null, it sets the bit in `task.got`, else it calls `mos_wait_link` with the offset of `out`. `Wait` number *n* returns 0 if `task.waiting` isn't 0, and is followed by `Point(n)`. `Return` stores the result and returns 1. `Rest` returns `mos_rest`.
   - The first `Start` of an `await` comes after `mos_wait_start(task, n)`, where *n* is the number of the next `Wait`.
   - In `await (a(), b(await c()))`, `a` is going on when `c` starts. Then `mos_wait_inside(task, n)` comes before `c`, and `mos_wait_rest(task, n, bits)` before the last `Wait`.
3. **`f.cancel(task)`**: a `switch` on `task.state` with the `cancel` parts. `Arrived` asks for the bit in `got`.
4. **`f`** itself, which others call: it fills the struct on its own stack, keeps what it was lent, and calls `mos_task_go`. If that gives null, the result is copied to the address in the last parameter.
5. The `mos_task_kind`, and a function that drops a result which nobody takes.

The struct is on the stack until the first real wait, and then moves into memory of its own. So nothing may point into it. Where a name of a pattern would, the function is lowered again and copies that value (`Choices::no_borrow` in `mosaic_c`).

A point can be inside of a loop. C needs a `switch` around it, for a graph it is no problem: a small program that comes back into the middle of a loop, with an `if` behind the point, gave the right results with Cranelift. One `await` can wait for 32 calls at most, as in `mosaic_c`.

### Components

The low form needs nothing new for them. A frame is a layout that starts with the parts of `mos_inst`. A handler, or a lambda that changes a `state`, gets the address of the frame; lambdas can't change other variables. What has to be decided is in the plan that `mosaic_c` makes for views: which cells depend on what, which bits `update` tests, what a handler can reach, where a view is among its siblings. `mosaic_low` reads this plan and writes functions with loads, stores and calls of `mos_…` functions, instead of C text. Styles and `mos_kind`s become `Data`.

### How it stays the same as `mosaic_c`

`mosaic_c` has 28,000 lines, works, and is being finished by others at the moment. Nothing of it moves until it is calm. What it finds out about a program is read, and not written a second time:

**Now.** `mosaic_low` depends on `mosaic_c` and starts with `mosaic_c::Cx::new(program, sources, options)`. Its public fields hold the decisions:

| From `Cx` | What it decides |
| --- | --- |
| `layouts` | What each type is (`Repr`), what is in a box, which optionals use a spare value, what is given as a pointer |
| `params()` | Which parameters are lent, given or changed |
| `analysis` | Which functions can call themselves, can stop, or rely on a check before them |
| `proofs` | Which checks aren't needed |
| `services`, `calls`, `effects`, `wrappers` | Which function a call of a service runs, what calls read and change. `Uses::of(&cx.calls, …)` answers for one function |

So a new decision of these reaches the low form with the next build. `mosaic_low` adds:

- **Sizes, offsets and alignment**, for the target. `Layout::size` in `mosaic_c` is only for choosing between two ways that are both right, and is counted for 64 bits.
- **The owners inside of a function**, by the [rules above](#owners-inside-of-a-function). This is the one place where a difference could hide, so rule 4 and the count of blocks look at every test.

Development uses `Options::develop`, as `mosaic_c` does. Then nobody looks for proofs, because that takes most of the time, and every check stays. LLVM uses `Options::release`.

**Later**, when `mosaic_c` is finished, files move with `git mv`, each in a commit of its own that changes no output (the expected files in `mosaic_c/tests/golden` say so):

| | Files | Lines | What has to be done |
| --- | --- | --: | --- |
| 1 | `types/circles.rs`, `types/layout.rs`, `target.rs` | 1,200 | Names for C stay behind in a table of `mosaic_c` |
| 2 | `analysis.rs`, `known.rs`, `services.rs` | 1,000 | Nothing. Now `mosaic_c` depends on `mosaic_low` instead of the other way |
| 3 | The decisions in `code/opened.rs` (lists that a loop opens once) and `code/flow.rs` | 300 | Split from the text around them |
| 4 | `views/plan.rs`, `reads.rs`, `reach.rs`, `facts.rs`, which are being written now | 1,000 | Nothing |
| 5 | Everything that writes C | | Stays. When the low form covers all programs, we try a printer for C from it, of about 2,500 lines. It replaces the 20,000 lines that write C today only if the C is as good to read and as fast |

**Until then, tests hold both together:**

- The same programs go through the interpreter, `mosaic_c` and the low form: `std.mos`, the random programs, async functions, and later whole windows with scripts. What each prints and returns, how it stops, and in which order, has to be the same.
- For the types of the same programs, one C file with a `_Static_assert` for the size of each struct and the offset of each field is compiled against what `mosaic_c` defines, for all targets.

## 2 Cranelift

Cranelift is a library in Rust that turns simple instructions into machine code. It would be a part of `mosaic` itself: 6 MB more, or 1.5 MB in a compressed download.

**Decided:**

- `mosaic_cranelift` walks through the low form once and calls `cranelift-frontend`. Variables stay variables: the library finds out which value is meant where. Blocks are sealed at the end (`seal_all_blocks`), since a `Point` can be anywhere.
- Always `opt_level=speed` and `backtracking`. The simplest settings save half of the time for small functions, but the code is more than twice as large and slower, and large functions take very long.
- **One convention**, that of the system, for all functions. Cranelift's `Fast` is the same on Linux, and nobody has to know which functions are called through an address.
- Every integer below 32 bits in a signature has `.sext()` or `.uext()`, by `Pass::signed`.
- `preserve_frame_pointers`, for the [way to a stop](#5-everything-else). `enable_probestack` with the strategy `inline`: it is off by default, and then a function with more than 4 KB on the stack can jump over the page that protects its end. On Windows that ends the process.
- Overflow: `sadd_overflow` and its relatives, for all sizes, and a branch to a block that is marked as cold. On x86-64 that is one `jo`. On arm64 this version makes four instructions of it for `+` (`adds`, `cset`, `ands`, `b.ne`) and three for `*`; computing with 64 bits needs six. Changed only if a measurement on real hardware says so.
- Behind each call that never returns stands a `trap`.
- `sdiv` and `srem` look for 0 and for the smallest number by -1 once more. That is one or two instructions beside a division.
- `floor`, `ceil` and `trunc` are calls of the C library on x86-64 without SSE4.1, so in all object files for it. The names `floor`, `ceil` and `trunc` have to be there.
- `min`, `max`, `%` and `round` of floats are written as the core has them, not with Cranelift's instructions of the same name, which treat NaN in another way. Cranelift never joins `a * b + c` into one rounding, so results are the same to the last digit.
- The version is fixed in `Cargo.toml`. 0.138 is the last one for our Rust 1.97; 0.139 needs 1.98.

### From a change to the screen

| | |
| --- | --- |
| Check, `mono`, `opt` | as today for the interpreter |
| Lowering | a tenth to a fifth of what Cranelift takes, and 40 ms once for the tables of seven languages, if the program asks for them |
| Cranelift, everything | 30 to 50 ms for `todo` on one core. Functions don't depend on each other, so four cores should need about a third |
| Cranelift, only what changed | about 1 ms. The code of a function is [kept](#code-that-is-kept) |
| Addresses, executable memory | 1 to 2 ms |
| A new start with the old state | that of the interpreter; measured in step 6 |

So a change is on the screen about 50 ms later than with the interpreter at first, and as fast as with it for most changes after that.

**Measured** for the 1,166 functions that the tests of the library need, 268 KB of code: 32 ms for `Cx`, 60 ms for the lowering, 206 ms for Cranelift with the checks of a test build turned off, on one busy core. The estimate for them was 100 to 190 ms, so those for `todo` are made a little larger here. 41 of the 60 ms went into `mosaic_locale::data::pack`, which looks for each unit of measurement in a list of all names; `mosaic_c` waits for the same. [Later measurements](#how-fast-it-is) have programs of 1,000 and 10,000 lines.

#### Code that is kept

It is kept under a hash of the function's low form, with the settings of Cranelift. Two things in that form change without a reason, because of what stands above or before the function in the file, and must not count:

- **Numbers** of functions and data. The hash and the addresses that are filled in use names.
- **Lines.** Whoever adds a line at the beginning of a file moves all that follows. So the code doesn't contain places. `Here`, and what a `Checked` hands to the core, is loaded from a table of the function: one `uint32_t` for each place that occurs in it, in this order. The hash has the numbers in the table, and the table is made again each time. The loads are in the cold blocks, so programs aren't slower. Object files contain the places themselves.

The code lives in the process of `mosaic run`. There is no file for it: a new start of `mosaic run` costs 50 ms once.

### Is it worth it to have both?

Yes, and **the interpreter stays the default** of `mosaic run`. In a window with controls, layout, text and painting are the same Rust code in both. The program's own part of a picture is short, and nobody sees a difference. The interpreter can also do what machine code can't: `mosaic why`, recording and going back, `explore`, tests that ask about everything, previews, and running on an iPhone.

Machine code is for programs that compute: games, simulations, drawing on a canvas, long lists. There, 3 to 13 times decides whether something runs smoothly while it is made. This is less than one would expect from an interpreter, so it isn't urgent: most programs never need it.

- `mosaic run --fast` runs machine code.
- When the program's own code takes more than 8 ms of a picture ten times in a row, `mosaic run` says so once in the terminal, with the name of the function and the option.
- They are never mixed in one running program. Values look different in the interpreter (numbers and Rust values) and in machine code (bytes and counts), so each call across the border would convert, and a shared list couldn't be changed in place.

### Can a program go on with its state?

Yes, when it is loaded again: after a change, and also from the interpreter to machine code and back. Never in the middle of a turn.

The interpreter does this already (`Session::reload`): it takes a picture of all states, starts the new program, and puts each value into the state with the same path, name and type. Loads start again, `mount` runs again, tasks and timers are gone. Machine code uses the same picture in the same format:

- For development, `mosaic_low` writes a table: for each component its states with name, type and offset, and for each type how it is made up. A program to ship doesn't have it.
- One reader and one writer in Rust go through memory with this table. The reader is the one that the tests of step 2 need anyway, to compare results with the interpreter.
- `mos_walk` of the core gives all frames that are there.

### A process of its own

`mosaic run --fast` starts itself a second time for the program. The first process watches files, checks, compiles and keeps code. The second has the window: it gets code and data through a pipe, fills in addresses, and runs. **Why:** machine code can end a process in ways that the interpreter can't: a stop ends it on purpose, recursion can fill the stack, and a C library can crash. Then the first process says what happened, and starts again after the next change. The second one sends it a picture of all states after a turn that changed them, but at most once a second. So a crash loses the last second.

The window stays open when a program is loaded again. For this, `mosaic_rt` has to end one program and start another in one process.

Symbols need no search. `mosaic` contains the core and `mosaic_rt`, and a table with the addresses of everything in `mosaic_low::core`. For the first steps, `cranelift-jit` puts code into memory. Step 6 replaces it with a loader of about 300 lines, because we need four things that it doesn't do: code that comes from another process, code that was kept, the tables of Windows, and `MAP_JIT` of macOS.

- It reserves one region of 128 MB when the process starts, and fills it from the front, each time that a program is loaded. A call on arm64 reaches that far, so all functions are `colocated`.
- The core can be farther away. For each of its functions there is a jump in the region, and calls go there.
- Addresses of data come from a table behind the code (`is_pic`). The data itself is in ordinary memory, because on a Mac a thread that runs code can't write to the region.
- On arm64 the cache for instructions is cleared after writing, on every system.

### What may be executed where

| | |
| --- | --- |
| Linux, Windows | Memory that was written can be made executable. Some hardened Linux systems forbid it; then `--fast` says so and the interpreter runs |
| Android | An app may do it with its own memory |
| macOS | Memory from `mmap` with `MAP_JIT`, `pthread_jit_write_protect_np` around each write, and `sys_icache_invalidate` after it. This works for every program. One that people download is signed for the *hardened runtime*. It needs the entitlement `com.apple.security.cs.allow-jit`, and [gets only one such region](https://developer.apple.com/documentation/apple-silicon/porting-just-in-time-compilers-to-apple-silicon) |
| iPhone, iPad | **No.** The system gives no app such memory, except under Xcode's debugger. So during development an app on a phone contains the interpreter and gets the IR. Fast code gets there as an object file, which is linked, signed and installed like any app, and that needs a Mac with Xcode |
| Simulator | A program of the Mac, with the rules of the Mac |

What is said about Apple's systems comes from their documentation and has to be tried on the Mac.

### Object files

The same generator writes object files with `cranelift-object`, for ELF, Mach-O and COFF, for a system other than the own one, too. They are for three things: tests on processors that aren't there (qemu, wine), phones, and `mosaic build --quick`: a program that is built without a C compiler. For ELF, `ObjectBuilder::unwind_info(true)` writes the tables for unwinding. What the library lacks, we add: these tables for Windows and macOS, and addresses for Windows on arm64.

### Programs without a C compiler

`mosaic build --quick` is there for programs with `run`, on Linux, for the computer that builds. `mosaic` has it only when it was built with `cargo build -p mosaic_cli --features quick`, since Cranelift makes it larger.

1. **`mosaic_c::whole::Line`** takes the function behind `run` out of the checked program, and leaves the component away that the checker puts around it. A function that waits, views, `on stop` and services that the app provides are refused, at their place in the program.
2. **The lowering** gets this one function. A service that has only one implementation, whose method needs no state and doesn't wait, is a plain call. `std.cli` is such a one. What can't be lowered is an error, `program.unsupported`, with the line and the reason. Nothing is left out in silence.
3. **`mosaic_cranelift::program::object`** writes the machine code, and `mosc_command`, a table with the name of the program, its files and its function.
4. **The core** was compiled when `mosaic` was: `build.rs` puts it, `direct.c` and `command.c` into an archive, which `mosaic` contains. `command.c` has `main` and `_start`, so not even the start files of a C compiler are needed.
5. **A linker** puts these together with `mosaic_rt`: `mold`, `ld.lld` or `ld`, or what `MOSAIC_LINKER` names. It reads the shared libraries of the C library directly.

**What it costs and gives**, measured on 30 December with a released `mosaic`, on 4 threads, with gcc for the way through C. Each build is of a changed program, the median of 5, with `mosaic_rt` in the cache:

| | `--quick` | Through C |
| --- | --: | --: |
| Build 25 lines that read options | 0.34 s | 0.99 s |
| Build 90 lines that compute | 0.26 s | 0.51 s |
| Build 2,708 lines, 300 functions and 150 structs | 0.80 s | 10.5 s |
| Size of the last one | 704 kB | 751 kB |
| `collatz` | 285 ms | 221 ms |
| `fib(38)` | 205 ms | 139 ms |
| `sieve` | 161 ms | 132 ms |
| `words` | 263 ms | 208 ms |
| `bodies` | 130 ms | 57 ms |

`mosaic` with the feature is 65.2 MB instead of 58.7 MB, and 18.9 MB instead of 17.5 MB when it is compressed with `xz`.

`mosaic_rt` is still built with cargo when it isn't in the cache and `MOSAIC_LIBRARY` names none. A computer without a C compiler needs a finished one.

### Why not a small C compiler in memory?

TinyCC compiles the 11,525 lines of the library's tests in 0.03 s, five times faster than Cranelift would, and needs none of this document. But its code is 1.7 to 5 times slower than Cranelift's, and for `bodies` hardly faster than the interpreter's. Its license (LGPL) and its slow development speak against making it a part of `mosaic`.

## 3 The core

The core stays in C. It is 7,000 lines, headers included, that are tested on every system, and the C generator needs it anyway. `mosaic` contains it, compiled by a build script.

The headers define 603 functions with their macros filled in. 359 of them can be called already. 244 exist only in headers. They fall into three groups:

| Group | What | Who |
| --- | --- | --- |
| **Written by the generators** | `+ - * / %`, shifts, comparing and converting of all numbers, `min`, `max`; `mos_keep`, `mos_left`; the checked index; `at`, `push` and the start of a change of a list when there is room and one owner; `for` over lists and over ASCII text; reading a cell; marking what changed | One table in `mosaic_low::core` says what each does, and the lowering writes it out. The generators themselves know only the operations of the low form |
| **Made for each type** | `keep`, `drop`, equality, hash, `mos_type`, `mos_fn_kind`, `mos_task_kind`, and what JSON has to know | The lowering, as functions and data |
| **New functions that can be called** | Everything else, about 110. The first three steps needed 40 | Two new C files, `direct.c` and `direct_json.c` |

`direct.c` has three kinds of functions:

1. **Twins.** `mos_str_drop` is only in a header, so `mosc_str_drop` calls it. One line each, most of them made with one macro. What changes only a text or a list takes it and gives the new one, so that its address stays in a register: `mos_str mosc_str_extend(mos_str given, const mos_part *parts, uint32_t count)`.
2. **Without structs by value.** 41 functions take or give small structs such as `mos_opt_i32`, `mos_view` or `mos_point`. Each system passes these in another way. Their twins take addresses: `void mosc_str_index_of(mos_opt_i32 *out, mos_str s, mos_str part, int32_t from)`.
3. **Without types.** Maps are macros, made again for each type. Here they are functions that get sizes and function pointers. (Sorting is written in Mosaic, so nothing is needed for it.)

   ```c
   typedef struct mosc_map_kind {
     mos_type entry;                             // its functions skip gaps
     uint32_t key_at, value_at, value_size;      // a set has values without bytes
     uint32_t (*hash)(const void *key);          // never 0, which marks a gap
     bool (*same)(const void *a, const void *b); // two keys
     const mos_type *key, *value;                // alone, because `put` keeps a key and `remove` drops one
   } mosc_map_kind;
   const void *mosc_map_get(const mos_map *m, const void *key, const mosc_map_kind *kind); // null when it isn't there
   void *mosc_map_open(mos_map **slot, const void *key, bool *found, const mosc_map_kind *kind); // the place of the value, to be filled at once
   mos_map *mosc_map_put(mos_map *given, const void *key, const void *value, const mosc_map_kind *kind);
   bool mosc_map_remove(mos_map **slot, const void *key, void *out, const mosc_map_kind *kind); // moves the value to `out`
   ```

   The key is always lent. This was tried: looking up an `int` in a map of 1,000 takes 19 ns instead of 15, and a `string` 27 instead of 26.

**JSON** is data. In C, each type gets a function that writes it and one that reads it. Here the lowering describes the type: what it is, where its parts are, their names, its default values and conditions. `direct_json.c` walks over that in 380 lines, and calls the same functions of the core for each number, text and message. This is slower than code for each type, and it is much less code to compile.

**Conditions that may stop.** A condition of a refinement type that stops counts as not true, as in the interpreter: `T.from(x)` gives `none`, and in JSON the value isn't of the type. The program goes on. So such a condition is called behind a `setjmp`, in `mosc_holds`, and `direct_json.c` does the same. A condition that can't stop is an ordinary call. What it had allocated before it stopped stays allocated.

**Kernels.** The operations on `Lanes<T>` are vectors of the C compiler and can't be called. In development, a kernel runs its *reference* function, which is ordinary Mosaic code and gives the same results. `over` is a loop around it, which the lowering makes, with `mos_stop_counts` for lists that aren't equally long. LLVM has vectors of its own ([section 5](#5-everything-else)).

### How layouts are held together

`mosaic_low::core` has a table of the structs of the core that generated code looks into: `mos_list`, `mos_text`, `mos_map`, `mos_fn`, `mos_task`, `mos_part`, `mos_frame`, `mos_inst`, `mos_kind`, `mos_app` and about 25 more, with name, offset and type of each field, and the `Sign` of each function that can be called. Parameters that take an owner over are called `given…` in the headers. For other systems than the own one (step 4), a test writes a C file from the table:

```c
_Static_assert(sizeof(mos_list) == 16 && offsetof(mos_list, room) == 8, "mos_list");
_Static_assert(__builtin_types_compatible_p(__typeof__(&mos_str_from), mos_text *(*)(const mos_part *, uint32_t)), "mos_str_from");
```

and compiles it with clang for each target that we have (`-ffreestanding -fsyntax-only -target …`). This was tried with seven targets, from Macs to phones with 32 bits: 0.02 s for each. It needs no such computer, no linker and no files of these systems, except for three small headers of our own in place of `math.h`, `string.h` and `setjmp.h`, and it says which field is wrong. `mosaic_rt/tests/layout.rs` does the same for Rust today.

## 4 LLVM

**Honestly: LLVM makes no faster programs than C through clang, because clang is LLVM.** What we could tell it in addition was tried:

| | C through clang | With more knowledge |
| --- | --: | --: |
| Changing all items of a list, for each | 0.465 ns | 0.468 ns: told that items and the head of a list never overlap |
| Adding up a list, checked, for each | 0.312 ns | 0.312 ns: the same |
| Looking up an `int` in a map | 15.3 ns, code for this type | 15.9 ns: the function without types, linked as LLVM's own code before optimizing |
| Looking up a `string` | 26.0 ns | 25.9 ns: the same |
| Building the example `todo.c`, 2,246 lines | 0.89 s | 0.64 to 0.69 s: `opt` and `llc`, without reading C |

So programs are as fast. A build takes a quarter less for this small file. For larger ones it is less than a tenth, because optimizing takes nearly all of the time. Then what is it for?

1. **Computers without a C compiler**, most of all with Windows, where Microsoft's needs several gigabytes. On a Mac it helps nobody: linking needs Apple's tools, and clang comes with them.
2. **Programs that are optimized, from the same low form as Cranelift.** Then there is one lowering for development and shipping, and in the end maybe no other.
3. **A third opinion.** Three generators that agree with the interpreter find mistakes in each other.
4. Lines and variables of Mosaic in a debugger, without going through C.

The first can also be had by fetching a C compiler. LLVM 18 with its linker, for all of its 44 kinds of processors, is 26 MB when it is compressed with `xz`. clang adds 12 MB and headers. `zig cc`, which `mosaic_c` can use today, is 97 to 107 MB from PyPI, and brings what is needed to link for every system. **So for now the better answer to "there is no C compiler" is to offer to fetch one**, and LLVM comes last.

**Decided, for when it is built:**

- **`mosaic_llvm` writes text** (`.ll`) and runs programs of LLVM. A linked library would add 25 to 120 MB to `mosaic`, need C++ to build it, and bind us to one version in one process. Reading text cost 0.05 s of 0.7 in the example.
- **Fetched at first need**, after asking, from our releases: `opt`, `llc` and `lld` with x86-64, arm64 and WebAssembly only, for each system, with a checksum in `mosaic`. The version is fixed. `MOSAIC_CC=clang` stays the way for people who don't want that.
- **What linking needs besides**: names of functions in the system's libraries. For Linux and Windows we write those small files from a list, for the functions that `mosaic_rt` really uses. macOS has them in Xcode.
- **The core comes as LLVM's own code**, compiled with clang of the same version when `mosaic` is released: 225 KB for a target, 135 KB compressed. It is linked before optimizing, with everything but `main` hidden, so that the twins of section 3 disappear again. This costs: the example takes 2.1 s instead of 0.7 then, because the whole core is optimized each time. With `--optimize balanced`, only `direct.c` and the short functions come along, and the rest is an ordinary object file.
- Overflow is `llvm.sadd.with.overflow`. No fast math, and nothing undefined: shifts and divisions are checked before, and `nsw` is only written where a proof says so. `srem` of the smallest number by -1 is undefined, and ends the process on x86-64, so `Rest` chooses 0 for -1 first, unless the divisor is another constant. Small integers have `signext` or `zeroext` in every signature and call. `Frame` is `llvm.frameaddress(0)`.

It replaces C as the default for a target only when it is better there in the numbers of [native.md](native.md#later-without-c).

## 5 Everything else

**Places in messages.** As in C: a check hands the core the number of the file and the line (`mos_at`). It costs nothing until it is needed. The message, the code and the order of effects before it are compared with the interpreter.

**The way to a stop.** For `mosaic run --fast`, the message also says which functions called which. All functions keep a frame pointer, so the core can walk back over them, and Cranelift tells for each address from which statement it came. It gets the number in the table of [places](#code-that-is-kept) for it (`set_srcloc`).

**Debuggers.** Object files get lines and names in DWARF, written with `gimli`, which Cranelift brings along, and CodeView only through LLVM. For code in memory, GDB and LLDB know an interface where a program hands them such an object (`__jit_debug_register_code`; on a Mac, LLDB wants `settings set plugin.jit-loader.gdb.enable on`). First lines and functions. Variables follow if somebody misses them: `print` and the interpreter are the better tools during development.

**Profiles.** On Linux, `--fast` writes the names of functions to `/tmp/perf-<pid>.map`, which `perf` reads. On macOS, Instruments shows only addresses for code in memory; there, an object file helps.

**Windows.** Every function gets its table for unwinding, in memory with `RtlAddFunctionTable` (and `RtlDeleteFunctionTable` before the next program) and in files in `.pdata` and `.xdata`: debuggers, crash reports and `longjmp` need it. In addition the core tells `setjmp` not to walk, because works that are cancelled ([cores.md](cores.md#4-native-programs)) and conditions of types jump over many calls, and walking takes time.

**Foreign C functions.** `mosaic_c` writes a C file for each library. It includes the header, and has a function for each foreign one, whose parameters are only numbers and pointers: `void mos_foreign0_moved(const mos_foreign_Line *line, double by, mos_foreign_Line *result)`. The low form calls these. So a C compiler is needed, once, until the declarations change, and `--fast` opens the result with `dlopen`. It is needed anyway: only it knows what a header says, such as whether a count is an `int` or a `size_t`, and what is a macro. And the compiler does what neither Cranelift nor LLVM does: passing structs by value, which has other rules on each system. What stands around the call is lowered: texts for C, checks of the result, handles. Libraries in Rust work in the same way, with their arguments in a block of bytes.

**Threads.** `in_background` wants each function that a work can reach a second time, with other counting, and a flag that is asked in loops ([cores.md](cores.md#4-native-programs)). `keep`, `release` and loops are visible in the low form, so this is a pass over it: about 200 lines, for all generators.

**Kernels.** A kernel's own versions need vectors. The low form gets the operations of `Lanes<T>` when LLVM does (step 8), and each becomes one or two of LLVM's. Cranelift has vectors of 128 bits, which are too few for `Lanes`; development uses the reference function.

**128 bits.** Mosaic has no such numbers. Multiplying `int64` with a check is one instruction that says whether it was too large. `extern` functions with `__int128` or `long double` are refused, as today.

**WebAssembly.** Not with Cranelift, which only reads it. `.exact` goes through C, and through LLVM when that is there. The low form has blocks and loops, so writing WebAssembly directly would be possible, but nobody needs it.

**Processors that Cranelift doesn't have.** Android phones with 32 bits get C. The low form knows how large a pointer is, so LLVM could do it, too.

## 6 Steps

Each step ends with something that works and that is compared with the interpreter. Sizes are lines of Rust without tests: 16,500 in all. They are estimates, and more likely too small than too large. For comparison: `mosaic_c` has about 16,000 lines for functions, types and foreign code, and 10,000 for views. The low form needs fewer, because it reads the decisions, and because it makes no text that people want to read.

**Steps 1 to 3 are there**, but for the type `Image`, and what belongs to views and to services with a state. So are object files, but only for programs [without a C compiler](#programs-without-a-c-compiler) on Linux. They took 9,300 lines of Rust and 530 of C, instead of 6,800.

| | What works then | Compared by | Lines |
| --- | --- | --- | --: |
| **1** | **Functions with numbers, in memory**: `bool`, integers, `float`, `char`, locals, `if`, `match` on numbers, loops, calls, recursion, `panic` with a constant text, all checks and stops. x86-64 and arm64, on the own computer | Random functions with random numbers, each of them also with values at the limits; the functions of `std.mos` that need no more | 1,800 |
| **2** | **Values with owners**: strings, structs, tuples, enums, optionals, boxes, lists, constants | The same, with the reader for results. No block may be left. `mosaic_fuzz::make::pure` | 2,500 |
| **3** | **All other functions**: closures, maps, sets, sorting, JSON, refinement types, kernels by their reference, the rest of the intrinsics | All of `mosaic_c/tests/std.rs` and `random.rs`. The first real numbers for speed and for the time to compile | 2,500 |
| **4** | **Async functions, and object files** for all systems, with tables and lines | `tasks.rs`; qemu, wine and the CI's computers | 1,600 |
| **5** | **Components**, without a window | The scripts and pictures that native programs are compared with today: trees, texts, order of effects | 4,500 |
| **6** | **`mosaic run --fast`**: the second process, the loader, code that is kept, state, Windows, macOS | Changing programs at random while they run, against the interpreter doing the same | 1,500 |
| **7** | **Foreign C functions** and works on other threads | `mosaic_c/tests/externs.rs` and `callbacks.rs`; the tests of `cores.md` | 500 |
| **8** | **LLVM**: text, the core as LLVM's code, lanes, the download | Everything above, and size, speed and time of builds against C | 1,800 |
| **9** | `mosaic_c`'s decisions live in `mosaic_low` | Its output doesn't change by a byte | moves |

**Where to stop and look.** After step 3 we wanted to know whether most functions are at least 3 times faster than in a released interpreter, and whether a program like `todo` compiles in 100 ms on one core. Otherwise `mosaic run --fast` isn't worth steps 5 and 6. [Six of seven functions are](#how-fast-it-is), and they are at most a third slower than C, but for two. From the size of its code we estimate about 85 ms for `todo`. So we go on. But 1.2 s for 10,000 lines is too long after each change, so **the next step isn't only step 4**. In this order:

1. **Cranelift on all cores, and code that is kept.** `in_memory` compiles one function after the other, though none needs another one. It becomes two parts: one that gives bytes and the addresses to fill in, for each function on any thread, and one that puts them into memory (`define_function_bytes` of `cranelift-module`). What the first gives is [kept under the hash](#code-that-is-kept) of its function. This is about 400 lines in `mosaic_cranelift`, and asks nothing of others. Then `Cx` and the lowering are what is left, 260 ms for 10,000 lines. 40 of them are `pack` in [`mosaic_locale`](#what-it-asks-of-others). For the rest, the lowering has to keep functions, too.
2. **Async functions**, as described [above](#async-functions). Everything that loads something or waits needs them, also in handlers of components.
3. **Lists that a loop opens once.** `mosaic_low` asks `mosaic_c` which ones, as it does for all other decisions. This needs [a function of its own](#what-it-asks-of-others) in `code/opened.rs`, and about 250 lines here. The random functions of `owned.rs` change lists in loops that go over them, so they say when it is wrong.
4. **Object files** for other systems than Linux come last, when phones or LLVM need them. With async functions, every program for the command line can be built without C.

Then the same question again: if changing one function of a program with 10,000 lines takes more than 50 ms until it runs, steps 5 and 6 wait. After step 5, step 8 can come before 6 if computers without a C compiler turn out to matter more.

### What is there

Two crates, and what [`mosaic build --quick`](#programs-without-a-c-compiler) needs of the others: `mosaic_c/src/whole/line.rs` and `mosaic_tools/src/build/quick.rs`.

```
crates/mosaic_low        lib.rs form.rs core.rs layout.rs check.rs print.rs lower/        depends on base, ir, c, locale
crates/mosaic_cranelift  lib.rs func.rs write.rs memory.rs program.rs build.rs            depends on low, cranelift-*
                         direct.c direct_json.c command.c
```

```rust
// mosaic_low
/// The functions `wanted`, and all that they call. Which of them can't be lowered yet, and what is missing for them. Those that
/// call such a function are missing, too, and none of them is in the module.
pub fn lower(cx: &mosaic_c::Cx, wanted: &[mosaic_ir::FuncId]) -> (Module, Vec<Missing>);
/// Mistakes in a module. See "What is checked".
pub fn check(module: &Module) -> Vec<Wrong>;
impl fmt::Display for Module {}
/// Runs `work` on a thread with a large stack: what works on a program calls itself as deep as the program is.
pub fn with_stack<R: Send>(work: impl FnOnce() -> R + Send) -> R;

// mosaic_cranelift
/// Machine code for this computer, ready to be called.
pub fn in_memory(module: &Module) -> Result<Code, Error>;
impl Code { pub fn function(&self, id: FnId) -> *const u8 }
// With the feature `programs`: `program::object` and `program::link`.
```

- `build.rs` compiles the C files of the core and the two new ones with the crate `cc`. For the tests, `mosaic_c/runtime/tests/fake_scene.c` stands in for the scene, as in the tests of `mosaic_c`. What needs tables (letters, languages, colours) is the runtime's own code in Rust: the tests contain `locale.rs` and `look.rs` of `mosaic_rt`.
- **A test calls** functions without parameters. Those with parameters get a small function in the IR that calls them with constants. `tests/stand_in.c` has `mos_stopped`, which notes code, message, file and line and goes back with `longjmp`, as `mosaic_c/tests/common/runner.c` does. It sets `mos_stack_end`, and calls `mos_start` before each function, since the core stops only once.
- **Results** are read out of memory with the layouts of `mosaic_low::layout`. So a wrong offset is seen, too.
- **What is compared**: the value to the last bit (all NaN count as one), what was printed, and the code, line and message of a stop. The interpreter gives the right answer. Calls for which it needs too many steps or too much memory are left out: its values are larger than ours. `mosaic_c` doesn't take part here, because it has its own tests against the interpreter.
- **Owners**: every function is called again by one that forgets the result. No block may be left then. Memory that was given back is overwritten, so that nobody can read it by accident.
- The lowering, the check and the generators call themselves as deep as a program is nested. So they run on threads with a stack of 512 MB, as in `mosaic_c/src/parallel.rs`.
- `Missing` keeps us honest: the tests print what can't be compiled yet, and why. How many functions agree is written into them, and may only go up.

| What the tests call | Functions that agree | Missing |
| --- | --: | --- |
| The functions of `mosaic_c/tests/of_std.mos` and those of the library that they need, with 12 random arguments each | 1,797 | 174: 60 with `Image`, 31 with views, 4 with async functions, 5 with zones of time, 3 that measure text, 27 for lanes, and functions of the library that only stand for something built in, with types that can't be compiled |
| The tests of the library in `mosaic_interp/tests/library`, made into functions | 300 | 1 with `Image`, 2 with lanes |
| Functions in `mosaic_interp/tests/random_programs.txt` | 2 | |
| The functions without components of all programs in `examples`, with 2 random arguments each | 3,070 | 32: 22 with `View`, 5 with `Image`, 2 that measure text, 2 with lanes, 1 with a type of tests |
| 200 programs of `mosaic_fuzz::make::pure` | 200 | |
| Random functions of `mosaic_ir/tests/common`, with 8 arguments each | 44 | |
| `edges.rs`: every operator for each type of numbers, with constants at both ends of the type on either side | 2,028 | |
| `owned.rs`: random functions with 24 parameters that take apart, change and give away what is still being read, half of them without `opt` | 159 | |
| `deep.rs`: functions that call themselves without an end, or have values that are nested too deep. They may stop in another place than the interpreter, but not with a signal | | |
| `large.rs`: a function with 4,000 statements, where the process may use only 2.6 GB of addresses | 1 | |

**What isn't compared.** The examples have 3,337 such functions. Of 235 it is only known that they can be compiled, and so it is for 298 of the library's and 247 of its tests: no random value can be made for a parameter, or the interpreter needs too long. The test says how many there are. Before 29 December it didn't, and left them out in silence.

`MOSAIC_SEED`, `MOSAIC_PROGRAMS` and `MOSAIC_CASES` ask for others and more, `MOSAIC_SIZE` and `MOSAIC_STOPS` for larger programs of the fuzzer and for more that stop, `MOSAIC_OPT=0` for the examples as they are before `opt`, and `MOSAIC_EXAMPLES` for the programs of another folder. Not all tests fit into one process with 4 GB, so call them one by one there. Of a program of the fuzzer that is wrong, the test also prints the smallest one that it finds.

### What was tried to prove it wrong

Once, on 25 December, with more seeds than the tests have. It wasn't done again since. All of it was compared with the interpreter: values, prints, stops with their lines, blocks that are left, with memory that is overwritten when it is given back.

| | Calls | Functions |
| --- | --: | --: |
| Integers at the ends of their types | 261,000 | 2,185 |
| `float`, `float32` and dimensions, with NaN, infinities and the largest numbers | 3,100 | 80 |
| Random functions in the IR | 12,500 | 1,557 |
| Written for this: lists, maps and texts that change while an index, a loop or an argument reads them; stops in the middle of an expression that has made several values; conditions, constants and kernels | 10,500 | 189 |
| JSON with random letters cut out and put in | 11,400 | 41 |
| Functions with 4,000 statements, 300 branches or 60 parameters; structs with 120 fields; enums with 400 cases | 97 | 17 |

**What was wrong**, and has a test now:

- A list in JSON that has the same item twice crashed when it was read as a `Set`.
- A lambda in an expression saw a list that the same expression changed after the lambda was made. Closures on the stack only borrow what they capture. Now they get an owner of their own when it changes while they are alive (found on 29 December in `own_jobs` of the library's cases).
- One large function took far too much time and memory: with 10,000 statements, 9.4 s and 5.5 GB. Cranelift keeps a table of all blocks for each variable that is set, and the lowering noted at each branch, for each variable, whether it owns something. Now a variable that is set in one place is a plain value for Cranelift, which most are, blocks are finished as soon as all jumps to them are there, and only owners are noted. The same function takes 1.5 s and 0.7 GB, one with 1,000 statements 0.1 s, and all other programs win a little, too.

**What is left**: when a condition stops while JSON is read, what it had allocated stays allocated. That is a mistake of the core, not of the generator.

### How fast it is

The time that the program worked, in milliseconds: the smallest of 21 runs, 9 for the interpreter, on a machine that was busy with other things. The interpreter is a released one without link-time optimization. The C version is what `mosaic_c` makes of the same functions for release, with clang 18 and `-O2`. `bench/` has only programs with windows, which can't be compiled before step 5, so these are the seven functions of [`bench.rs`](../../crates/mosaic_interp/examples/bench.rs) again.

| | Interpreter | Machine code | C | Faster than the interpreter | Slower than C |
| --- | --: | --: | --: | --: | --: |
| `collatz`: divisions, a loop in a loop | 169 | 30 | 24 | 5.7 times | 1.2 times |
| `mix`: `%` and bits | 232 | 94 | 88 | 2.5 | 1.1 |
| `fib(32)`: calls | 243 | 12 | 9 | 20 | 1.3 |
| `waves`: `float` | 144 | 38 | 42 | 3.8 | 0.9 |
| `sieve`: a list that grows, then changes | 709 | 50 | 43 | 14 | 1.2 |
| `bodies`: structs in a list | 28 | 4.9 | 1.2 | 5.7 | 4.1 |
| `words`: short texts, searched and joined | 156 | 31 | 19 | 5.1 | 1.6 |

`bodies` is slow because a loop looks before each change of an item whether the list has one owner, and before each look at an item how many there are. C asks once before the loop, which `mosaic_c` decides in `code/opened.rs`. Short texts are slower because C writes the calls that put them together into the function, and here they stay calls.

**From source to machine code**, on one core. The programs are modules of the fuzzer, each with its own types, which have more functions than people write in as many lines:

| | 1,072 lines, 716 functions | 9,855 lines, 5,187 functions |
| --- | --: | --: |
| The checker, with the library | 82 ms | 225 ms |
| `mono` | 30 | 70 |
| `opt` | 10 | 15 |
| `Cx`: what `mosaic_c` finds out | 25 | 72 |
| Lowering | 14 | 187 |
| Cranelift | 135 | 928 |
| **Together** | **296** | **1,497** |
| Machine code | 171 KB | 1,144 KB |

The interpreter needs only the first three rows. So machine code adds 0.17 s for the first and 1.2 s for the second. Cranelift's part grows with the code, and it is by far the largest. `cargo test --release -p mosaic_cranelift -- --ignored --nocapture --test-threads 1 speed` measures all this again.

## What it asks of others

Only the first four are about what is there now.

| Where | What | For |
| --- | --- | --- |
| `mosaic_c/runtime/src/base.c`, `num.c` | The words of the interpreter for five stops, which the core says in another way: "position 3 is outside of a list with 1 item", "division by zero", "shift by a negative amount or by more bits than there are", "`round` of NaN isn't an `int`" with the name of the function, "a number can be written with 0 to 100 decimals, not with 101". `mosaic_js/runtime` has the words of the core | A stop says the same everywhere. The tests leave these messages out until then |
| `mosaic_c/runtime/src/base.c` | `mos_trying`: what a condition allocated before it stopped is given back. Now `longjmp` loses it, 3 blocks for each value in a small example | JSON from outside can't fill the memory, here and in `mosaic_c` |
| `mosaic_c/runtime/src/json.c` | Three messages of the interpreter (`json/tape.rs`). A wrong letter inside of a number or a text is named, with its own column: `"-a"` gives "unexpected 'a' in line 1, column 2". A text that ends inside of one gives "the text ends too early". Letters are written as Rust does it, such as `'\n'`. And "a value nested more than 1000 deep can't be written as JSON" has the line. `mosaic_js/runtime/src/json.js` has a third wording for this one | A stop, and an error that a program shows, say the same everywhere |
| `mosaic_c/src/code/place.rs` | An index of a place that is outside of its list stops at the line of the statement, as in the interpreter. `mosaic_c` names the line of the index, `cx.at(e.span)`. After inlining, that can be a line of another function | Stops name the same line everywhere |
| `mosaic_c/runtime/src/base.c`, `include/mosaic/base.h` | On Windows, `setjmp` without walking: `_setjmp(buffer, NULL)` with MinGW, and `Frame = 0` in the buffer afterwards with Microsoft's compiler | Step 4. The works of `cores.md` win from it, too |
| `mosaic_c/runtime` | `direct.c` moves here from `mosaic_cranelift` when both generators use it | Step 8 |
| `mosaic_c/src/code/opened.rs` | The question "may this loop open the list once?" as a function of its own, without text | The next step. `bodies` is then about 4 times faster |
| `mosaic_locale/src/data.rs` | `pack` asks a set whether a program needs a unit, not each name in turn | A start that is 40 ms shorter, here and in `mosaic_c` |
| `mosaic_c/src/views` | The plan is public and has no C in it | Step 5 |
| `mosaic_c/src/code/externs/mod.rs`, `c.rs` | `Cx::libraries` is public, and so is how each value crosses (`Foreign`, `Wire`), so that the lowering calls the functions in the C file | Step 7 |
| `mosaic_rt` | One process can end a program and start another one while the window stays open. `mos_end` frees everything already; the numbers and queues in `task.c` and `stopping` in `base.c` have to start again | Step 6 |
| `mosaic_cli` | `run --fast`, and the hint when the program's own code is slow | Step 6 |
| `mosaic_interp` | The picture of all states as a format of its own, without `Value` | Step 6 |

## What can go wrong

- **Two lowerings live side by side for a long time.** That is the price of not stopping anybody. The shared decisions and the tests keep it small, and step 9 ends it.
- **A new feature of the language reaches `mosaic_c` first.** Then the low form says `Missing`, and `--fast` names the function and runs the interpreter. It never guesses.
- **Cranelift changes its interface** with every version, about once a month. All calls are in `mosaic_cranelift`, and we take a new version only when we need something from it.
- **A mistake in Cranelift.** It is rare, because browsers and servers run on it, and our tests compare every result. For a mistake that we find, `mosaic build` isn't affected.
