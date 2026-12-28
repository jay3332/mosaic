//! Functions of a C library: what crosses the border, what is checked there, and when handles are closed.

mod common;

use std::path::{Path, PathBuf};

use common::{End, Ran, difference, run_with, ways};
use mosaic_base::{SourceMap, Span};
use mosaic_c::File;
use mosaic_ir::builder::*;
use mosaic_ir::{
    BinaryOp, Count, Expr, ExprKind, Extern, ExternFunc, ExternId, ForeignEnum, FuncBody, FuncId,
    IntTy, Memory, Opaque, Refined, Ty, TyId, TypeTable as T,
};

const HEADER: &str = r#"
#include <stddef.h>
#include <stdint.h>
typedef struct Point { int32_t x; double y; } Point;
typedef struct Line { Point from; float width; } Line;
typedef struct box Box;
#ifdef __cplusplus
extern "C" {
#endif
int add(int a, int b);
const char *greet(const char *name);
int32_t divide(int32_t a, int32_t b, int32_t *rest);
Line moved(Line line, double by);
void origin(Point *to, int *count);
unsigned total(const unsigned char *bytes, size_t count);
double mean(const double *xs, int count);
uint32_t letter(int32_t n);
int8_t percent(int8_t n);
Box *open_box(int32_t left);
int take_from(Box *box);
int open_two(Box **a, Box **b);
void close_box(Box *box);
int closed_boxes(void);
/* One of these is what `int64_t` is, and the other one isn't. */
#if defined(__APPLE__) && defined(__LP64__)
typedef long other;
typedef unsigned long uother;
#else
typedef long long other;
typedef unsigned long long uother;
#endif
int halves(other n, other *half, uother *rest);
void thirds(int64_t n, int64_t *third, int64_t *rest);
other sum_of(const other *xs, size_t count);
int64_t last_of(const int64_t *xs, int count);
/* Memory that C gives, in every form that a header has for it. */
unsigned char *doubled(const uint8_t *bytes, size_t count, int *size);
void give_back(void *memory);
int given_back(void);
const void *part(int from, int count);
size_t part_size(int from, int count);
const char *middle(const char *text, int *size);
int explain(int n, char **problem);
void rest_of(const char *text, const char **rest);
int squares(int n, other **all, int *size);
const int64_t *cubes(int n);
int fill(char *buffer);
/* Queries need the base that they come from. */
typedef struct base Base;
typedef struct query Query;
typedef struct Pair { Query *query; int32_t n; } Pair;
Base *open_base(int32_t n);
void close_base(Base *base);
Query *prepare(Base *base, int32_t n);
int prepare_two(Base *base, Query **a, Query **b);
Pair prepare_pair(Pair from);
int step(Query *query);
void close_query(Query *query);
const char *closings(void);
/* Numbers with names: an enum, and macros. */
typedef enum { MODE_READ = 1, MODE_WRITE = 40, MODE_BOTH = MODE_WRITE + 1 } mode;
#define ANSWER_OK 0
#define ANSWER_BUSY (-5)
#define ANSWER_AGAIN 0
#define ANSWER_LARGE 0x7fffffff
extern int last_answer;
uint8_t small_answer(int32_t n);
typedef struct Opened { mode how; int32_t n; } Opened;
int mode_number(mode it);
int try_it(int32_t n);
mode next_mode(mode it, int *answer);
Opened opened(Opened from);
"#;

const LIBRARY: &str = r#"
#include "boxes.h"
#include <stdlib.h>
#include <string.h>
struct box { int32_t left; };
static int closed;
int last_answer = 3;
uint8_t small_answer(int32_t n) { return (uint8_t)n; }
int add(int a, int b) { return a + b; }
const char *greet(const char *name) {
  static char text[64] = "Hi ";
  if (!name) return "Hi";
  if (!strcmp(name, "nobody")) return NULL;
  if (!strcmp(name, "broken")) return "\xC3(\xE2\x82\xE2\x82\xAC\xFF";
  strcpy(text + 3, name);
  return text;
}
int32_t divide(int32_t a, int32_t b, int32_t *rest) { *rest = a % b; return a / b; }
Line moved(Line line, double by) { line.from.x += 1; line.from.y += by; line.width *= 2; return line; }
void origin(Point *to, int *count) { to->y = 0.5; *count = 3; }
unsigned total(const unsigned char *bytes, size_t count) {
  unsigned sum = 0;
  for (size_t i = 0; i < count; i++) sum += bytes[i];
  return sum;
}
double mean(const double *xs, int count) {
  double sum = 0;
  for (int i = 0; i < count; i++) sum += xs[i];
  return count ? sum / count : 0;
}
uint32_t letter(int32_t n) { return (uint32_t)n; }
int8_t percent(int8_t n) { return n; }
Box *open_box(int32_t left) {
  if (left < 0) return NULL;
  Box *box = malloc(sizeof *box);
  box->left = left;
  return box;
}
int take_from(Box *box) { return box->left--; }
int open_two(Box **a, Box **b) { *a = open_box(1); *b = NULL; return 2; }
void close_box(Box *box) { closed++; free(box); }
int closed_boxes(void) { return closed; }
int halves(other n, other *half, uother *rest) { *half = n / 2; *rest = (uother)(n % 2); return 1; }
void thirds(int64_t n, int64_t *third, int64_t *rest) { *third = n / 3; *rest = n % 3; }
other sum_of(const other *xs, size_t count) {
  other sum = 0;
  for (size_t i = 0; i < count; i++) sum += xs[i];
  return sum;
}
int64_t last_of(const int64_t *xs, int count) { return xs[count - 1]; }
static int returned;
unsigned char *doubled(const uint8_t *bytes, size_t count, int *size) {
  unsigned char *all = malloc(2 * count + 1);
  for (size_t i = 0; i < count; i++) all[2 * i] = all[2 * i + 1] = bytes[i];
  *size = (int)(2 * count);
  return all;
}
void give_back(void *memory) { returned++; memset(memory, 'x', 1); free(memory); }
int given_back(void) { return returned; }
const void *part(int from, int count) {
  static const char all[] = "0123456789";
  return count == 0 || from < 0 ? NULL : all + from;
}
size_t part_size(int from, int count) { return from < 0 ? 0 : (size_t)count; }
const char *middle(const char *text, int *size) { *size = (int)strlen(text) - 2; return text + 1; }
int explain(int n, char **problem) {
  if (n > 0) {
    *problem = malloc(8);
    strcpy(*problem, "no \xFF!");
  }
  return -n;
}
void rest_of(const char *text, const char **rest) { *rest = text + 1; }
int squares(int n, other **all, int *size) {
  *all = malloc(sizeof **all * (size_t)(n + 1));
  for (int i = 0; i < n; i++) (*all)[i] = (other)i * i * 5000000000;
  *size = n;
  return 0;
}
const int64_t *cubes(int n) {
  static int64_t all[8];
  for (int i = 0; i < 8; i++) all[i] = i * i * i;
  return n > 8 ? NULL : all;
}
int fill(char *buffer) { buffer[0] = 0; return 1; }
struct base { int32_t n, open; };
struct query { Base *base; int32_t n; };
static char closing[64], told[64];
static void closes(int32_t n) { closing[strlen(closing)] = (char)('0' + n); }
Base *open_base(int32_t n) {
  Base *base = malloc(sizeof *base);
  *base = (Base){n, 0};
  return base;
}
void close_base(Base *base) {
  if (base->open) strcat(closing, "!");
  closes(base->n);
  free(base);
}
Query *prepare(Base *base, int32_t n) {
  Query *query = malloc(sizeof *query);
  *query = (Query){base, n};
  base->open++;
  return query;
}
int prepare_two(Base *base, Query **a, Query **b) { *a = prepare(base, 2); *b = prepare(base, 3); return 5; }
Pair prepare_pair(Pair from) { return (Pair){prepare(from.query->base, from.n), from.n + 1}; }
int step(Query *query) { return 10 * query->base->n + query->n; }
void close_query(Query *query) { query->base->open--; closes(query->n); free(query); }
const char *closings(void) {
  strcpy(told, closing);
  memset(closing, 0, sizeof closing);
  return told;
}
int mode_number(mode it) { return (int)it; }
int try_it(int32_t n) { return n == 1 ? ANSWER_BUSY : n == 2 ? ANSWER_LARGE : n; }
mode next_mode(mode it, int *answer) {
  *answer = it == MODE_READ ? ANSWER_BUSY : 3;
  return it == MODE_READ ? MODE_WRITE : MODE_BOTH;
}
Opened opened(Opened from) { return (Opened){next_mode(from.how, &from.n), from.n}; }
"#;

/// Name, name in the library, parameters, result, and which parameters are results.
type Foreign<'a> = (&'a str, &'a str, &'a [TyId], TyId, &'a [bool]);

/// Makes the functions of the library, and gives them by name.
fn library(b: &mut Builder, all: &[Foreign]) -> Vec<FuncId> {
    let id = ExternId(b.program.externs.len() as u32);
    let mut funcs = Vec::new();
    for (index, (name, foreign, params, ret, outs)) in all.iter().enumerate() {
        let params: Vec<_> = params.iter().map(|ty| ("x", *ty)).collect();
        let func = b.declare(name, &params, *ret);
        b.program.funcs[func].body = FuncBody::Extern(id, index as u32);
        funcs.push(ExternFunc {
            func,
            foreign: (name != foreign).then(|| (*foreign).to_owned()),
            outs: outs.to_vec(),
            memory: Vec::new(),
            keeps: Vec::new(),
            is_const: false,
        });
    }
    let ids = funcs.iter().map(|f| f.func).collect();
    b.program.externs.push(Extern {
        lang: "c".into(),
        source: "boxes.h".into(),
        options: Vec::new(),
        funcs,
        span: Span::default(),
    });
    ids
}

/// A folder with the header.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("a folder");
    std::fs::write(folder.join("boxes.h"), HEADER).expect("written");
    folder
}

fn value(text: &str) -> End {
    End::Value(text.into())
}

fn stop(code: &str, message: &str) -> End {
    End::Stop {
        code: code.into(),
        line: 0,
        message: message.into(),
    }
}

#[test]
fn a_library_in_c() {
    let mut b = Builder::new();
    let [int8, byte, uint32] = [IntTy::I8, IntTy::U8, IntTy::U32].map(|ty| b.ty(Ty::Int(ty)));
    let [int64, uint64] = [IntTy::I64, IntTy::U64].map(|ty| b.ty(Ty::Int(ty)));
    let wide = b.list(int64);
    let halves_ty = b.tuple(&[T::INT, int64, uint64]);
    let thirds_ty = b.tuple(&[int64, int64]);
    let opaque = b.program.opaques.push(Opaque {
        name: "Box".into(),
        foreign: Some("Box *".into()),
        close: None,
        cancel: None,
    });
    let box_ty = b.ty(Ty::Opaque(opaque));
    let point = b.strukt("Point", &[], &[("x", T::INT), ("y", T::FLOAT)]);
    let point_ty = b.struct_ty(point);
    let line = b.strukt("Line", &[], &[("from", point_ty), ("width", T::FLOAT32)]);
    let line_ty = b.struct_ty(line);
    let is_percent = b.func("is_percent", &[("x", int8)], T::BOOL, |f| {
        let least = make(ExprKind::Const(mosaic_ir::Const::Int(-1)), int8);
        lt(least, f.param(0))
    });
    let percent = b.program.refined.push(Refined {
        name: "Percent".into(),
        base: int8,
        condition: is_percent,
        span: Span::default(),
        count: None,
    });
    let percent_ty = b.ty(Ty::Refined(percent));
    let [maybe_text, maybe_box, bytes, floats] = [
        b.optional(T::STR),
        b.optional(box_ty),
        b.list(byte),
        b.list(T::FLOAT),
    ];
    let [with_rest, with_count, two] = [
        b.tuple(&[T::INT, T::INT]),
        b.tuple(&[point_ty, T::INT]),
        b.tuple(&[T::INT, maybe_box, maybe_box]),
    ];
    let funcs = library(
        &mut b,
        &[
            ("sum", "add", &[T::INT, T::INT], T::INT, &[]),
            ("greet", "greet", &[T::STR], T::STR, &[]),
            ("greet_some", "greet", &[maybe_text], maybe_text, &[]),
            (
                "divide",
                "divide",
                &[T::INT, T::INT],
                with_rest,
                &[false, false, true],
            ),
            ("moved", "moved", &[line_ty, T::FLOAT], line_ty, &[]),
            ("origin", "origin", &[], with_count, &[true, true]),
            ("total", "total", &[bytes], uint32, &[]),
            ("mean", "mean", &[floats], T::FLOAT, &[]),
            ("letter", "letter", &[T::INT], T::CHAR, &[]),
            ("percent", "percent", &[int8], percent_ty, &[]),
            ("open_box", "open_box", &[T::INT], box_ty, &[]),
            ("open_some", "open_box", &[T::INT], maybe_box, &[]),
            ("take_from", "take_from", &[box_ty], T::INT, &[]),
            ("open_two", "open_two", &[], two, &[true, true]),
            ("close_box", "close_box", &[box_ty], T::VOID, &[]),
            ("closed_boxes", "closed_boxes", &[], T::INT, &[]),
            (
                "halves",
                "halves",
                &[int64],
                halves_ty,
                &[false, true, true],
            ),
            (
                "thirds",
                "thirds",
                &[int64],
                thirds_ty,
                &[false, true, true],
            ),
            ("sum_of", "sum_of", &[wide], int64, &[]),
            ("last_of", "last_of", &[wide], int64, &[]),
        ],
    );
    let [
        sum,
        greet,
        greet_some,
        divide,
        moved,
        origin,
        total,
        mean,
        letter,
        percent,
        open_box,
        open_some,
        take_from,
        open_two,
        close_box,
        closed_boxes,
        halves,
        thirds,
        sum_of,
        last_of,
    ] = funcs[..]
    else {
        unreachable!()
    };
    b.program.opaques[opaque].close = Some(close_box);

    let mut cases: Vec<(FuncId, End)> = Vec::new();
    let mut case = |b: &mut Builder, ret: TyId, end: End, body: &dyn Fn(&mut Body<'_>) -> Expr| {
        let name = format!("case{}", cases.len());
        cases.push((b.func(&name, &[], ret, |f| body(f)), end));
    };
    let of = |kind, ty| make(kind, ty);
    let small = |n: i128, ty| of(ExprKind::Const(mosaic_ir::Const::Int(n)), ty);
    case(&mut b, T::INT, value("5"), &|f| {
        f.call(sum, vec![int(2), int(3)])
    });
    case(&mut b, T::STR, value("\"Hi Ana\""), &|f| {
        f.call(greet, vec![string("Ana")])
    });
    let is_no = |what: &str, ty: &str, name: &str| {
        stop(
            "extern.result",
            &format!("the foreign function `{name}` gave {what}, which isn't a `{ty}`"),
        )
    };
    case(&mut b, T::STR, is_no("null", "string", "greet"), &|f| {
        f.call(greet, vec![string("nobody")])
    });
    // `E2 82` is one part of a character, and `FF` never is any.
    case(
        &mut b,
        T::STR,
        value("\"\u{fffd}(\u{fffd}€\u{fffd}\""),
        &|f| f.call(greet, vec![string("broken")]),
    );
    case(&mut b, T::STR, stop("extern.argument", "*"), &|f| {
        f.call(greet, vec![string("a\0b")])
    });
    case(&mut b, maybe_text, value("!\"Hi\""), &|f| {
        f.call(greet_some, vec![of(ExprKind::None, maybe_text)])
    });
    case(&mut b, maybe_text, value("~"), &|f| {
        let name = f.some(string("nobody"));
        f.call(greet_some, vec![name])
    });
    case(&mut b, with_rest, value("(-3,-1,)"), &|f| {
        f.call(divide, vec![int(-7), int(2)])
    });
    case(&mut b, line_ty, value("((2,2.5,),3,)"), &|f| {
        let from = of(ExprKind::Struct(vec![int(1), float(0.5)]), point_ty);
        let line = of(
            ExprKind::Struct(vec![
                from,
                of(ExprKind::Const(mosaic_ir::Const::Float(1.5)), T::FLOAT32),
            ]),
            line_ty,
        );
        f.call(moved, vec![line, float(2.0)])
    });
    case(&mut b, with_count, value("((0,0.5,),3,)"), &|f| {
        f.call(origin, vec![])
    });
    case(&mut b, uint32, value("600"), &|f| {
        let items = [100, 250, 250].map(|n| small(n, byte)).to_vec();
        let items = f.list(byte, items);
        f.call(total, vec![items])
    });
    case(&mut b, T::FLOAT, value("1.5"), &|f| {
        let items = f.list(T::FLOAT, vec![float(1.0), float(2.0)]);
        f.call(mean, vec![items])
    });
    case(&mut b, T::CHAR, value("#955"), &|f| {
        f.call(letter, vec![int(955)])
    });
    case(
        &mut b,
        T::CHAR,
        is_no("a number that isn't a character", "char", "letter"),
        &|f| f.call(letter, vec![int(0xD800)]),
    );
    case(&mut b, percent_ty, value("7"), &|f| {
        f.call(percent, vec![small(7, int8)])
    });
    case(
        &mut b,
        percent_ty,
        is_no("a value", "Percent", "percent"),
        &|f| f.call(percent, vec![small(-7, int8)]),
    );
    // A handle is closed once, when nobody has it any more.
    case(&mut b, T::INT, value("1"), &|f| {
        let (a, first) = f.bind("a", f.call(open_box, vec![int(5)]));
        let (list, second) = {
            let items = vec![f.get(a), f.get(a)];
            let list = f.list(box_ty, items);
            f.bind("list", list)
        };
        let used = discard(f.call(take_from, vec![f.get(a)]));
        let gone = assign(list, f.list(box_ty, vec![]));
        let inner = block(
            vec![first, second, used, gone],
            f.call(take_from, vec![f.get(a)]),
        );
        let (left, inner) = f.bind("left", inner);
        // 5 was taken before, so 4 is left, and the box is closed by now.
        block(
            vec![inner],
            add(f.call(closed_boxes, vec![]), sub(f.get(left), int(4))),
        )
    });
    case(&mut b, T::INT, stop("extern.closed", "*"), &|f| {
        let (a, first) = f.bind("a", f.call(open_box, vec![int(5)]));
        block(
            vec![first, discard(f.call(close_box, vec![f.get(a)]))],
            f.call(take_from, vec![f.get(a)]),
        )
    });
    case(&mut b, T::INT, is_no("null", "Box", "open_box"), &|f| {
        let opened = f.call(open_box, vec![int(-1)]);
        f.call(take_from, vec![opened])
    });
    case(&mut b, T::BOOL, value("true"), &|f| {
        of(
            ExprKind::Is(
                Box::new(f.call(open_some, vec![int(-1)])),
                Box::new(mosaic_ir::Pattern::None),
            ),
            T::BOOL,
        )
    });
    case(&mut b, T::INT, value("2"), &|f| {
        of(
            ExprKind::Field(Box::new(f.call(open_two, vec![])), 0),
            T::INT,
        )
    });
    // More than 32 bits, behind pointers to both types that have 64.
    const LARGE: i128 = 9_000_000_000_000_001;
    case(&mut b, halves_ty, value("(1,4500000000000000,1,)"), &|f| {
        f.call(halves, vec![small(LARGE, int64)])
    });
    case(&mut b, thirds_ty, value("(3000000000000000,1,)"), &|f| {
        f.call(thirds, vec![small(LARGE, int64)])
    });
    for (func, right) in [(sum_of, "9000000000000008"), (last_of, "7")] {
        case(&mut b, int64, value(right), &|f| {
            let items = vec![small(LARGE, int64), small(7, int64)];
            let items = f.list(int64, items);
            f.call(func, vec![items])
        });
    }

    run_cases(b, &cases, "boxes", 4);
}

/// A handle that comes out of a call with another one keeps that open, and is closed before it.
#[test]
fn handles_keep_others_open() {
    let mut b = Builder::new();
    let [base, query] = ["Base", "Query"].map(|name| {
        b.program.opaques.push(Opaque {
            name: name.into(),
            foreign: Some(format!("{name} *")),
            close: None,
            cancel: None,
        })
    });
    let [base_ty, query_ty] = [base, query].map(|of| b.ty(Ty::Opaque(of)));
    let maybe = b.optional(query_ty);
    let two = b.tuple(&[T::INT, maybe, maybe]);
    let pair = b.strukt("Pair", &[], &[("query", query_ty), ("n", T::INT)]);
    let pair_ty = b.struct_ty(pair);
    let funcs = library(
        &mut b,
        &[
            ("open_base", "open_base", &[T::INT], base_ty, &[]),
            ("close_base", "close_base", &[base_ty], T::VOID, &[]),
            ("prepare", "prepare", &[base_ty, T::INT], query_ty, &[]),
            (
                "prepare_two",
                "prepare_two",
                &[base_ty],
                two,
                &[false, true, true],
            ),
            ("prepare_pair", "prepare_pair", &[pair_ty], pair_ty, &[]),
            ("step", "step", &[query_ty], T::INT, &[]),
            ("close_query", "close_query", &[query_ty], T::VOID, &[]),
            ("closings", "closings", &[], T::STR, &[]),
        ],
    );
    let [
        open_base,
        close_base,
        prepare,
        prepare_two,
        prepare_pair,
        step,
        close_query,
        closings,
    ] = funcs[..]
    else {
        unreachable!()
    };
    b.program.opaques[base].close = Some(close_base);
    b.program.opaques[query].close = Some(close_query);

    let mut cases: Vec<(FuncId, End)> = Vec::new();
    // What a function gives, and then what was closed when it was done.
    let shown = b.tuple(&[T::INT, T::STR]);
    let mut case = |b: &mut Builder, end: End, body: &dyn Fn(&mut Body<'_>) -> Expr| {
        let name = format!("case{}", cases.len());
        let inner = b.func(&format!("{name}_inner"), &[], T::INT, |f| body(f));
        b.program.funcs[inner].is_pure = false;
        let outer = b.func(&name, &[], shown, |f| {
            let (n, first) = f.bind("n", f.call(inner, vec![]));
            let all = vec![f.get(n), f.call(closings, vec![])];
            block(vec![first], make(ExprKind::Tuple(all), shown))
        });
        cases.push((outer, end));
    };
    // Nobody has the base any more, but the query needs it.
    case(&mut b, value("(12,\"21\",)"), &|f| {
        let opened = f.call(open_base, vec![int(1)]);
        let (q, first) = f.bind("q", f.call(prepare, vec![opened, int(2)]));
        block(vec![first], f.call(step, vec![f.get(q)]))
    });
    // Closing the base closes its queries, the newest first, and no other handle. They are still in variables then.
    case(&mut b, value("(57,\"532174\",)"), &|f| {
        let (a, first) = f.bind("a", f.call(open_base, vec![int(1)]));
        let (other, second) = f.bind("other", f.call(open_base, vec![int(4)]));
        let query = |f: &mut Body<'_>, name, of, n| {
            let made = f.call(prepare, vec![f.get(of), int(n)]);
            f.bind(name, make(ExprKind::Struct(vec![made, int(n)]), pair_ty))
        };
        let (q2, third) = query(f, "q2", a, 2);
        let (q3, fourth) = query(f, "q3", a, 3);
        let (left, fifth) = query(f, "left", other, 7);
        let (q5, sixth) = query(f, "q5", a, 5);
        let closed = discard(f.call(close_base, vec![f.get(a)]));
        let n = |f: &Body<'_>, of| f.field(f.get(of), 1);
        let used = add(n(f, q2), add(n(f, q3), n(f, q5)));
        let query = make(ExprKind::Field(Box::new(f.get(left)), 0), query_ty);
        block(
            vec![first, second, third, fourth, fifth, sixth, closed],
            add(f.call(step, vec![query]), used),
        )
    });
    // Also those behind `out` parameters and in structs. The last one keeps the first query, and that the base.
    case(&mut b, value("(5,\"321\",)"), &|f| {
        let opened = f.call(open_base, vec![int(1)]);
        let (all, first) = f.bind("all", f.call(prepare_two, vec![opened]));
        let given = make(ExprKind::Field(Box::new(f.get(all)), 0), T::INT);
        block(vec![first], given)
    });
    case(&mut b, value("(13,\"321\",)"), &|f| {
        let opened = f.call(open_base, vec![int(1)]);
        let from = f.call(prepare, vec![opened, int(2)]);
        let from = make(ExprKind::Struct(vec![from, int(3)]), pair_ty);
        let (made, first) = f.bind("made", f.call(prepare_pair, vec![from]));
        let query = make(ExprKind::Field(Box::new(f.get(made)), 0), query_ty);
        block(vec![first], f.call(step, vec![query]))
    });
    case(&mut b, stop("extern.closed", "*"), &|f| {
        let (a, first) = f.bind("a", f.call(open_base, vec![int(1)]));
        let (q, second) = f.bind("q", f.call(prepare, vec![f.get(a), int(2)]));
        let closed = discard(f.call(close_base, vec![f.get(a)]));
        block(vec![first, second, closed], f.call(step, vec![f.get(q)]))
    });

    run_cases(b, &cases, "bases", 4);
}

/// The numbers of cases are those of the header.
#[test]
fn the_header_numbers_the_cases() {
    let mut b = Builder::new();
    let mut foreign = |b: &mut Builder, name: &str, ty: &str, names: &[(&str, &str)]| {
        let cases: Vec<(&str, &[TyId])> = names.iter().map(|(name, _)| (*name, &[][..])).collect();
        let id = b.enumeration(name, &[], &cases);
        b.program.enums[id].foreign = Some(ForeignEnum {
            ty: ty.into(),
            names: names.iter().map(|(_, name)| (*name).into()).collect(),
        });
        b.ty(Ty::Enum(id, Vec::new()))
    };
    let modes = [
        ("write", "MODE_WRITE"),
        ("read", "MODE_READ"),
        ("both", "MODE_BOTH"),
    ];
    let mode = foreign(&mut b, "Mode", "mode", &modes);
    let answers = [
        ("ok", "ANSWER_OK"),
        ("busy", "ANSWER_BUSY"),
        // The first case has a number that two of them have.
        ("again", "ANSWER_AGAIN"),
        ("large", "ANSWER_LARGE"),
    ];
    let answer = foreign(&mut b, "Answer", "int", &answers);
    let maybe = b.optional(answer);
    let next = b.tuple(&[mode, maybe]);
    let opened = b.strukt("Opened", &[], &[("how", mode), ("n", T::INT)]);
    let opened_ty = b.struct_ty(opened);
    let funcs = library(
        &mut b,
        &[
            ("mode_number", "mode_number", &[mode], T::INT, &[]),
            ("try_it", "try_it", &[T::INT], answer, &[]),
            ("try_some", "try_it", &[T::INT], maybe, &[]),
            ("next_mode", "next_mode", &[mode], next, &[false, true]),
            ("opened", "opened", &[opened_ty], opened_ty, &[]),
        ],
    );
    let [mode_number, try_it, try_some, next_mode, open] = funcs[..] else {
        unreachable!()
    };
    let case = |i, ty| make(ExprKind::Variant(i, Vec::new()), ty);
    let mut cases: Vec<(FuncId, End)> = Vec::new();
    let mut add = |b: &mut Builder, ty: TyId, end: End, body: &dyn Fn(&mut Body<'_>) -> Expr| {
        let name = format!("case{}", cases.len());
        cases.push((b.func(&name, &[], ty, |f| body(f)), end));
    };
    for (i, number) in [40, 1, 41].into_iter().enumerate() {
        add(&mut b, T::INT, value(&number.to_string()), &|f| {
            f.call(mode_number, vec![case(i as u32, mode)])
        });
    }
    // The value of a case is its position.
    for (n, case) in [(0, 0), (1, 1), (2, 3)] {
        add(&mut b, answer, value(&format!("{case}")), &|f| {
            f.call(try_it, vec![int(n)])
        });
        add(&mut b, maybe, value(&format!("!{case}")), &|f| {
            f.call(try_some, vec![int(n)])
        });
    }
    add(&mut b, answer, stop("extern.result", "*"), &|f| {
        f.call(try_it, vec![int(7)])
    });
    add(&mut b, maybe, value("~"), &|f| {
        f.call(try_some, vec![int(7)])
    });
    add(&mut b, next, value("(0,!1,)"), &|f| {
        f.call(next_mode, vec![case(1, mode)])
    });
    add(&mut b, next, value("(2,~,)"), &|f| {
        f.call(next_mode, vec![case(0, mode)])
    });
    add(&mut b, opened_ty, value("(0,-5,)"), &|f| {
        let from = make(ExprKind::Struct(vec![case(1, mode), int(9)]), opened_ty);
        f.call(open, vec![from])
    });
    run_cases(b, &cases, "numbers", 4);
}

/// Runs functions in as many ways, each in the order in which they are here, and compares how they end.
fn run_cases(mut b: Builder, cases: &[(FuncId, End)], name: &str, count: usize) {
    for case in cases {
        b.program.funcs[case.0].is_pure = false;
    }
    let program = b.finish();
    let folder = folder(name);
    let library = [File {
        name: "boxes.c".into(),
        text: LIBRARY.into(),
    }];
    let funcs: Vec<FuncId> = cases.iter().map(|c| c.0).collect();
    for way in ways(count) {
        let ran = run_with(
            &program,
            &SourceMap::default(),
            &funcs,
            &way,
            &[f64::INFINITY],
            &library,
            std::slice::from_ref(&folder),
        );
        let ran = ran
            .unwrap_or_else(|e| panic!("{}: {e}", way.name))
            .remove(0);
        for (i, (ran, (_, end))) in ran.into_iter().zip(cases).enumerate() {
            let (mut ran, mut right) = (
                ran,
                Ran {
                    printed: Vec::new(),
                    end: end.clone(),
                },
            );
            if let (End::Stop { message, line, .. }, End::Stop { message: right, .. }) =
                (&mut ran.end, &mut right.end)
            {
                *line = 0;
                if right == "*" {
                    right.clone_from(message);
                }
            }
            assert!(
                ran == right,
                "{}, call {i}: {}",
                way.name,
                difference(&ran, &right)
            );
        }
    }
}

/// Says how much memory C gives and who frees it, for the functions in the order of `library`.
fn know(b: &mut Builder, func: FuncId, memory: Vec<Memory>) {
    let funcs = &mut b.program.externs.raw[0].funcs;
    let known = funcs.iter_mut().find(|f| f.func == func);
    known.expect("a function of the library").memory = memory;
}

fn counted(count: Count) -> Memory {
    Memory {
        count: Some(count),
        free: None,
    }
}

fn freed(count: Option<Count>) -> Memory {
    Memory {
        count,
        free: Some("give_back".into()),
    }
}

/// `count:` and `free:`: what C gives is copied right after the call, and then C gets its memory back.
#[test]
fn memory_from_c_is_copied() {
    let mut b = Builder::new();
    let [byte, int64] = [IntTy::U8, IntTy::I64].map(|ty| b.ty(Ty::Int(ty)));
    let [bytes, wide] = [byte, int64].map(|ty| b.list(ty));
    let [maybe_bytes, maybe_text] = [bytes, T::STR].map(|ty| b.optional(ty));
    let with_size = b.tuple(&[bytes, T::INT]);
    let text_size = b.tuple(&[T::STR, T::INT]);
    let explained = b.tuple(&[T::INT, maybe_text]);
    let squared = b.tuple(&[T::INT, wide, T::INT]);
    let two = [T::INT, T::INT];
    let funcs = library(
        &mut b,
        &[
            ("doubled", "doubled", &[bytes], with_size, &[false, true]),
            ("same", "doubled", &[bytes], with_size, &[false, true]),
            ("given_back", "given_back", &[], T::INT, &[]),
            ("part", "part", &two, maybe_bytes, &[]),
            ("whole", "part", &two, bytes, &[]),
            ("part_text", "part", &two, T::STR, &[]),
            ("middle", "middle", &[T::STR], text_size, &[false, true]),
            ("explain", "explain", &[T::INT], explained, &[false, true]),
            ("rest_of", "rest_of", &[T::STR], T::STR, &[false, true]),
            (
                "squares",
                "squares",
                &[T::INT],
                squared,
                &[false, true, true],
            ),
            ("cubes", "cubes", &[T::INT], wide, &[]),
            ("too_many", "cubes", &[T::INT], wide, &[]),
        ],
    );
    let [
        doubled,
        same,
        given_back,
        part,
        whole,
        part_text,
        middle,
        explain,
        rest_of,
        squares,
        cubes,
        too_many,
    ] = funcs[..]
    else {
        unreachable!()
    };
    let binary = |op, a, b| Count::Binary(op, Box::new(a), Box::new(b));
    let size = Count::Call("part_size".into(), vec![Count::Param(0), Count::Param(1)]);
    let none = Memory::default;
    know(&mut b, doubled, vec![freed(Some(Count::Param(1))), none()]);
    let twice = binary(BinaryOp::Mul, Count::Items(0), Count::Number(2));
    know(&mut b, same, vec![freed(Some(twice)), none()]);
    for func in [part, whole] {
        know(&mut b, func, vec![counted(size.clone())]);
    }
    know(&mut b, part_text, vec![counted(Count::Param(1))]);
    know(&mut b, middle, vec![counted(Count::Param(1)), none()]);
    know(&mut b, explain, vec![none(), freed(None)]);
    know(
        &mut b,
        squares,
        vec![none(), freed(Some(Count::Param(2))), none()],
    );
    know(&mut b, cubes, vec![counted(Count::Param(0))]);
    let large = binary(BinaryOp::Mul, Count::Param(0), Count::Number(i64::MAX));
    let large = binary(BinaryOp::Add, large, Count::Number(9));
    know(&mut b, too_many, vec![counted(large)]);

    let mut cases: Vec<(FuncId, End)> = Vec::new();
    let mut case = |b: &mut Builder, ret: TyId, end: End, body: &dyn Fn(&mut Body<'_>) -> Expr| {
        let name = format!("case{}", cases.len());
        cases.push((b.func(&name, &[], ret, |f| body(f)), end));
    };
    let is_no = |what: &str, ty: &str, name: &str| {
        stop(
            "extern.result",
            &format!("the foreign function `{name}` gave {what}, which isn't a `{ty}`"),
        )
    };
    let small = |n: i128| make(ExprKind::Const(mosaic_ir::Const::Int(n)), byte);
    for func in [doubled, same] {
        case(&mut b, with_size, value("([7,7,9,9,],4,)"), &|f| {
            let items = f.list(byte, vec![small(7), small(9)]);
            f.call(func, vec![items])
        });
    }
    case(&mut b, with_size, value("([],0,)"), &|f| {
        let items = f.list(byte, vec![]);
        f.call(doubled, vec![items])
    });
    // Each of the three was given back once.
    case(&mut b, T::INT, value("3"), &|f| f.call(given_back, vec![]));
    case(&mut b, maybe_bytes, value("![50,51,]"), &|f| {
        f.call(part, vec![int(2), int(2)])
    });
    case(&mut b, maybe_bytes, value("~"), &|f| {
        f.call(part, vec![int(-1), int(2)])
    });
    case(&mut b, bytes, value("[52,]"), &|f| {
        f.call(whole, vec![int(4), int(1)])
    });
    // Nothing can be anywhere, but something can't be nowhere.
    case(&mut b, bytes, value("[]"), &|f| {
        f.call(whole, vec![int(4), int(0)])
    });
    case(&mut b, T::STR, value("\"345\""), &|f| {
        f.call(part_text, vec![int(3), int(3)])
    });
    case(&mut b, T::STR, is_no("null", "string", "part_text"), &|f| {
        f.call(part_text, vec![int(-3), int(3)])
    });
    case(
        &mut b,
        T::STR,
        is_no("a negative count", "string", "part_text"),
        &|f| f.call(part_text, vec![int(3), int(-3)]),
    );
    case(&mut b, text_size, value("(\"ell\",3,)"), &|f| {
        f.call(middle, vec![string("Hello")])
    });
    case(&mut b, explained, value("(0,~,)"), &|f| {
        f.call(explain, vec![int(0)])
    });
    case(&mut b, explained, value("(-4,!\"no \u{fffd}!\",)"), &|f| {
        f.call(explain, vec![int(4)])
    });
    case(&mut b, T::STR, value("\"ello\""), &|f| {
        f.call(rest_of, vec![string("Hello")])
    });
    case(
        &mut b,
        squared,
        value("(0,[0,5000000000,20000000000,],3,)"),
        &|f| f.call(squares, vec![int(3)]),
    );
    case(&mut b, wide, value("[0,1,8,]"), &|f| {
        f.call(cubes, vec![int(3)])
    });
    // It needs more than 64 bits.
    let shown = mosaic_ir::print::ty(&b.program, wide).to_string();
    case(
        &mut b,
        wide,
        is_no("a negative count", &shown, "too_many"),
        &|f| f.call(too_many, vec![int(7)]),
    );
    case(&mut b, T::INT, value("5"), &|f| f.call(given_back, vec![]));

    run_cases(b, &cases, "memory", 1);
}

/// The header is asked, so a declaration that doesn't agree with it isn't built.
#[test]
fn declarations_agree_with_the_header() {
    let folder = folder("wrong_boxes");
    let mut b = Builder::new();
    let int64 = b.ty(Ty::Int(IntTy::I64));
    let large_rest = b.tuple(&[T::INT, int64]);
    let with_text = b.tuple(&[T::INT, T::STR]);
    let rest = [false, false, true];
    let wrong: [(&str, &[TyId], TyId, &[bool]); 7] = [
        ("add", &[T::INT], T::INT, &[]),
        ("add", &[T::INT, T::STR], T::INT, &[]),
        ("mean", &[T::INT, T::INT], T::FLOAT, &[]),
        ("divided", &[], T::INT, &[]),
        ("add", &[int64, int64], T::INT, &[]),
        // It would write 32 bits of 64.
        ("divide", &[T::INT, T::INT], large_rest, &rest),
        // It fills memory of the caller, and gives no address.
        ("fill", &[], with_text, &[true]),
    ];
    for (name, params, ret, outs) in wrong {
        let mut b = Builder::new();
        let int64 = b.ty(Ty::Int(IntTy::I64));
        b.tuple(&[T::INT, int64]);
        b.tuple(&[T::INT, T::STR]);
        let func = library(&mut b, &[("wrong", name, params, ret, outs)])[0];
        let main = b.func("main", &[], ret, |f| {
            let args = params
                .iter()
                .map(|ty| {
                    if *ty == T::STR {
                        string("a")
                    } else {
                        make(ExprKind::Const(mosaic_ir::Const::Int(1)), *ty)
                    }
                })
                .collect();
            f.call(func, args)
        });
        for way in &common::WAYS[..2] {
            let result = run_with(
                &b.program,
                &SourceMap::default(),
                &[main],
                way,
                &[f64::INFINITY],
                &[],
                std::slice::from_ref(&folder),
            );
            let Err(message) = result else {
                panic!("{}: `{name}` is accepted", way.name)
            };
            assert!(
                message.starts_with(
                    "the C library \"boxes.h\" isn't there, or doesn't have what is declared here"
                ),
                "{}: `{name}`: {message}",
                way.name
            );
        }
    }
}

/// A case is a constant of the header, and its number one of the type that is written for the enum.
#[test]
fn cases_agree_with_the_header() {
    let folder = folder("wrong_cases");
    let wrong = [
        ("small_answer", "uint8_t", "ANSWER_LARGE"),
        ("small_answer", "uint8_t", "ANSWER_BUSY"),
        ("try_it", "int", "last_answer"),
        ("try_it", "int", "ANSWER_MISSING"),
    ];
    for (asked, ty, name) in wrong {
        let mut b = Builder::new();
        let id = b.enumeration("Answer", &[], &[("ok", &[]), ("other", &[])]);
        b.program.enums[id].foreign = Some(ForeignEnum {
            ty: ty.into(),
            names: vec!["ANSWER_OK".into(), name.into()],
        });
        let answer = b.ty(Ty::Enum(id, Vec::new()));
        let func = library(&mut b, &[("wrong", asked, &[T::INT], answer, &[])])[0];
        let main = b.func("main", &[], answer, |f| f.call(func, vec![int(0)]));
        for way in &common::WAYS[..2] {
            let result = run_with(
                &b.program,
                &SourceMap::default(),
                &[main],
                way,
                &[f64::INFINITY],
                &[],
                std::slice::from_ref(&folder),
            );
            let Err(message) = result else {
                panic!("{}: `{name}` is accepted as `{ty}`", way.name)
            };
            assert!(
                message.starts_with(
                    "the C library \"boxes.h\" isn't there, or doesn't have what is declared here"
                ),
                "{}: `{name}`: {message}",
                way.name
            );
        }
    }
}
