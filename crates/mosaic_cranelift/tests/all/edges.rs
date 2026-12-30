//! Functions about numbers at the ends of their types: each operator with variables, and with constants on both sides.

use std::fmt::Write;

use mosaic_ir::IntTy;

const INTS: [(&str, IntTy); 8] = [
    ("int8", IntTy::I8),
    ("int16", IntTy::I16),
    ("int", IntTy::I32),
    ("int64", IntTy::I64),
    ("uint8", IntTy::U8),
    ("uint16", IntTy::U16),
    ("uint32", IntTy::U32),
    ("uint64", IntTy::U64),
];

const OPERATORS: [(&str, &str); 8] = [
    ("add", "+"),
    ("sub", "-"),
    ("mul", "*"),
    ("div", "/"),
    ("rem", "%"),
    ("and", "&"),
    ("or", "|"),
    ("xor", "^"),
];

/// What is there once for each type. `NAME` is its name in the names of functions, `Name` in those of types, `MOST` its largest number.
const FOR_EACH: &str = r#"
func NAME_smaller(a: TYPE, b: TYPE) -> (bool, bool, bool, bool, bool, bool) = (a < b, a <= b, a > b, a >= b, a == b, a != b)
func NAME_between(a: TYPE, b: TYPE) -> (TYPE, TYPE, TYPE) = (min(a, b), max(a, b), clamp(a, min(b, 3), max(b, 3)))
func NAME_texts(a: TYPE) -> (string, string) = ("$a", "<$a|$a>")
func NAME_left(a: TYPE, b: int) -> (TYPE, TYPE) = (a << b.modulo(BITS), a << (b.modulo(BITS + 2) - 1))
func NAME_right(a: TYPE, b: int) -> (TYPE, TYPE) = (a >> b.modulo(BITS), a >> (b.modulo(BITS + 2) - 1))
func NAME_shifted(b: int) -> (TYPE, TYPE) { let one: TYPE = 1; let most: TYPE = MOST; return (one << b, most >> b) }
func NAME_to_the_end() -> int { var n = 0; let end: TYPE = MOST; for i in (end - 3)..end { n += 1; if i == end { n += 100 } }; return n }
func NAME_rounds(a: TYPE, b: TYPE) -> (int, TYPE) { var n = 0; var last = a; for i in a..b { n += 1; last = i; if n > 300 { break } }; return (n, last) }
func NAME_rounds_before(a: TYPE, b: TYPE) -> (int, TYPE) { var n = 0; var last = a; for i in a..<b { if n > 300 { break }; n += 1; if n % 3 == 0 { continue }; last = i }; return (n, last) }
func NAME_kind(a: TYPE) -> int = match a { case LEAST => 1  case MOST => 2  case 7 => 3  case 1 => 4  case 100..120 => 5  case _ => 9 }
func NAME_inside(a: TYPE, b: TYPE) -> (bool, bool) = (a in 1..b, a in b..<MOST)
func NAME_items(xs: List<TYPE>, i: int, b: TYPE) -> List<TYPE> { var ys = xs; ys[i & 1] += b; ys[i & 1] *= b; ys[0] -= 1; ys[0] /= b; ys[0] %= 7; return ys }
struct NameRow { is_first: bool, x: TYPE, y: uint8 }
func NAME_field(row: NameRow, b: TYPE) -> NameRow { var r = row; r.x += b; r.y = 9; r.x -= 1; return r }
func NAME_set(xs: List<TYPE>, y: TYPE) -> (Set<TYPE>, bool, bool, List<TYPE>) { var s = Set.from(xs); let a = s.insert(y); let b = s.remove(MOST); return (s, a, b, s.to_list().sorted()) }
func NAME_map(xs: Map<TYPE, TYPE>, y: TYPE) -> (Map<TYPE, TYPE>, TYPE?, TYPE?) { var m = xs; let a = m[y]; m[y] = MOST; let b = m.remove(0); return (m, a, b) }
func NAME_maybe(a: TYPE?, b: TYPE) -> (TYPE, bool, TYPE?, bool) = (a ?? b, a == none, if b == 0 { none } else { a }, a == b)
func NAME_json(a: List<TYPE>, b: Map<TYPE, bool>, c: TYPE?) -> string = json.encode((a, b, c))
func NAME_read(a: TYPE, b: int) -> string = match json.decode<TYPE>("$a${if b % 2 == 0 { "" } else { "${b & 7}" }}") { case ok(x) => "$x"  case error(e) => e.message }
enum NameKind { case one(TYPE)  case two(TYPE, bool, TYPE)  case none_yet }
func NAME_cases(a: NameKind, b: NameKind) -> (bool, TYPE) = (a == b, match a { case one(x) => x  case two(x, true, _) => x  case two(_, _, y) => y  case none_yet => 5 })
"#;

const SIGNED: &str = r#"
func NAME_minus(a: TYPE) -> TYPE = -a
func NAME_negative(a: TYPE) -> int { if a < -1 { return 1 }; if -1 == a { return 2 }; return 3 }
"#;

/// Functions about every type of whole numbers.
pub fn integers() -> String {
    let mut out = String::new();
    for (ty, int) in INTS {
        let (least, most) = int.range();
        let mut constants = vec![0, 1, 2, 3, 7, 8, most, most - 1, most / 2, most / 2 + 1];
        let mut texts = FOR_EACH.to_owned();
        if least < 0 {
            constants.extend([-1, -2, -7, least, least + 1]);
            texts += SIGNED;
        }
        let bits = 128 - (most - least).leading_zeros();
        out += &texts
            .replace("NAME", ty)
            .replace("Name", &format!("{}{}", ty[..1].to_uppercase(), &ty[1..]))
            .replace("TYPE", ty)
            .replace("BITS", &bits.to_string())
            .replace("LEAST", &least.to_string())
            .replace("MOST", &most.to_string());
        for (name, operator) in OPERATORS {
            _ = writeln!(
                out,
                "func {ty}_{name}(a: {ty}, b: {ty}) -> {ty} = a {operator} b"
            );
            for (i, x) in constants.iter().enumerate() {
                if *x != 0 || !matches!(operator, "/" | "%") {
                    _ = writeln!(
                        out,
                        "func {ty}_{name}_{i}(a: {ty}) -> {ty} = a {operator} ({x})"
                    );
                }
                _ = writeln!(
                    out,
                    "func {ty}_{name}_of_{i}(a: {ty}) -> {ty} = ({x}) {operator} a"
                );
            }
        }
        for (i, x) in constants.iter().enumerate() {
            _ = writeln!(
                out,
                "func {ty}_beside_{i}(a: {ty}) -> (bool, bool, bool, bool) = (a < ({x}), a <= ({x}), a >= ({x}), a == ({x}))"
            );
        }
        for (other, _) in INTS {
            if !matches!((ty, other), ("uint64", _) | (_, "int" | "int64")) {
                let wide = if ty == "int64" { "a" } else { "int64(a)" };
                _ = writeln!(
                    out,
                    "func {ty}_from_{other}(a: {ty}) -> {other}? = {other}.from({wide})"
                );
            }
        }
    }
    out
}

/// Functions about numbers with a fraction, and about dimensions.
pub const FRACTIONS: &str = r#"
func arith(a: float, b: float) -> (float, float, float, float, float, float) = (a + b, a - b, a * b, a / b, a % b, -a)
func arith32(a: float32, b: float32) -> (float32, float32, float32, float32, float32, float32) = (a + b, a - b, a * b, a / b, a % b, -a)
func cmp(a: float, b: float) -> (bool, bool, bool, bool, bool, bool) = (a < b, a <= b, a > b, a >= b, a == b, a != b)
func cmp32(a: float32, b: float32) -> (bool, bool, bool, bool, bool, bool) = (a < b, a <= b, a > b, a >= b, a == b, a != b)
func ncmp(a: float, b: float) -> (bool, bool, bool, bool, bool, bool) = (!(a < b), !(a <= b), !(a > b), !(a >= b), !(a == b), !(a != b))
func ifs(a: float, b: float) -> int { if a < b { return 1 }; if a >= b { return 2 }; if !(a <= b) { return 3 }; return 4 }
func whiles(a: float, b: float) -> (int, float) { var x = a; var n = 0; while x < b && n < 50 { x = x * 2.0 + 1.0; n += 1 }; return (n, x) }
func tuple_order(a: (float, int), b: (float, int)) -> (bool, bool, bool, bool, bool, bool) = (a < b, a <= b, a > b, a >= b, a == b, a != b)
func tuple_order2(a: (string, float32, bool), b: (string, float32, bool)) -> (bool, bool) = (a == b, a != b)
func tuple_order3(a: (string, uint8, float), b: (string, uint8, float)) -> (bool, bool, bool, bool) = (a < b, a <= b, a > b, a >= b)
func to_int(a: float) -> int = a.round()
func to_int2(a: float) -> int = a.floor()
func to_int3(a: float) -> int = a.ceil()
func to_int4(a: float) -> int = a.truncate()
func froms(a: float) -> (int?, int64?) = (int.from(a), int64.from(a))
func f32s(a: float) -> (float32, string, float) = (a.to_float32(), "${a.to_float32()}", float(a.to_float32()))
func ints32(a: int, b: int64, c: uint32, d: int8, e: uint16) -> (float, float, float, float, float) = (float(a), b.to_float(), float(c), float(d), float(e))
func ints_f32(d: int8, e: uint16, i: int16, u: uint8) -> (float32, float32, float32, float32) = (float32(d), float32(e), float32(i), float32(u))
func texts(a: float, b: float32) -> string = "$a $b ${a * 2.0}|${-a}"
func text1(a: float) -> string = "$a"
func fixed(a: float, d: int) -> string = a.fixed(d & 7)
func fixed2(a: float, d: int) -> string = a.fixed(d)
func maths(a: float, b: float) -> (float, float, float, float) = (a.sqrt(), a.abs(), min(a, b), max(a, b))
func maths2(a: float, b: float) -> (float, float, float, float) = (a.sin(), a.cos(), a.exp(), a.sqrt())
func maths3(a: float, b: float) -> (float, float) = (a.pow(b), a.tan())
func clamped(a: float, b: float, c: float) -> float = clamp(a, min(b, c), max(b, c))
func sorted(a: List<float>) -> (List<float>, List<float>) = (a.sorted(), a.sorted().reversed())
func minmax(a: List<float>) -> (float, float) = (a.min(), a.max())
func keys(a: List<float>, b: float) -> (Set<float>, bool, bool) { var s = Set.from(a); return (s, s.contains(b), s == Set.from(a)) }
func nan_keys(a: List<float>, m: Map<float, int>) -> (int, bool, Map<float, int>, bool) {
  var s = Set.from(a)
  let nan = 0.0 / 0.0
  let first = s.insert(nan)
  let second = s.insert(-nan)
  var n = m
  n[nan] = 3
  n[-0.0] = 4
  n[0.0] = 5
  return (s.count, first && !second, n, n == n)
}
func eqs(a: List<float>, b: float?) -> (bool, bool, bool, bool) = (a == a, b == b, [a] == [a], (a, b) != (a, b))
func eqs2(a: Map<string, float>, b: Map<string, List<float32?>>) -> (bool, bool) = (a == a, b == b)
struct F { a: float32, b: float, c: float32 }
func structs(f: F, g: F) -> (bool, F, F) = (f == g, F(g.a, f.b, f.c), f)
func consts(a: float) -> (bool, bool, bool, float, float) = (a == 0.0, a < 0.5, a > 1e300, a * 0.1, 1.0 / a)
func match_float(a: float) -> int = match a { case 0.0 => 1  case 0.5 => 2  case 1.0..2.5 => 3  case 3.0..<100.0 => 4  case _ => 5 }
func px_ops(a: px, b: px, k: float, n: int) -> (px, px, px, px, float, px, bool, string) = (a + b, a - b, a * k, a / k, a / b, a % b, a >= b, "$a $b")
func deg_ops(a: deg, b: deg, k: float) -> (deg, deg, deg, deg, float, deg, bool, string) = (a + b, a - b, a * k, a / k, a / b, a % b, a >= b, "$a $b")
func dur_ops(a: Duration, b: Duration, k: float) -> (Duration, Duration, Duration, Duration, float, Duration, bool, string) = (a + b, a - b, a * k, a / k, a / b, a % b, a >= b, "$a $b")
func fr_ops(a: fr, b: fr, k: float) -> (fr, fr, float, string) = (a + b, a * k, a / b, "$a $b")
func byte_ops(a: ByteSize, b: ByteSize) -> (ByteSize, ByteSize, float, bool, string) = (a + b, a - b, a / b, a >= b, "$a $b")
func byte_scale(a: ByteSize, k: float) -> ByteSize = a * k
func byte_scale2(a: ByteSize, k: float) -> ByteSize = a / k
func byte_scale3(a: ByteSize, k: Ratio) -> ByteSize = a * k
func byte_rem(a: ByteSize, b: ByteSize) -> ByteSize = a % b
func byte_neg(a: ByteSize) -> ByteSize = -a
func byte_max(a: ByteSize, b: ByteSize) -> (ByteSize, ByteSize) = (min(a, b), max(a, b))
func rgbs(r: int, g: int, b: int, a: float) -> Color = rgb(r, g, b)
func assign(a: float, b: List<float>, i: int) -> List<float> { var x = b; x[i] += a; x[i] *= a; x[i] -= 1.0; x[i] /= 3.0; return x }
func assign32(a: float32, b: List<float32>, i: int) -> List<float32> { var x = b; x[i] += a; x[i] *= a; x[i] -= a; x[i] /= a; return x }
func json_float(a: float, b: List<float32>, c: float?) -> string = json.encode((a, b, c))
func sum(xs: List<float>) -> float { var s = 0.0; for x in xs { s += x * x }; return s }
func fma(a: float, b: float, c: float) -> (float, float, float) = (a * b + c, a * b - c, c - a * b)
func fma32(a: float32, b: float32, c: float32) -> (float32, float32, float32) = (a * b + c, a * b - c, c - a * b)
func assoc(a: float) -> (float, float, float, float) = (a + 0.0, a - 0.0, 0.0 - a, a * 1.0)
func assoc2(a: float) -> (float, float, float, float) = (a * 0.0, a - a, a / a, 0.0 + a)
func neg_zero(a: float) -> (float, float, float) = (a * -1.0, -(0.0 - a), 0.0 / a)
func ratio_ops(a: Ratio, b: Ratio) -> (Ratio, Ratio, float, string) = (a + b, a - b, a / b, "$a $b")
func colors(c: Color, d: Color) -> (Color, Color, bool) = (c, d, c == d)
func parse(a: string) -> (float?, int?, int64?) = (float.parse(a), int.parse(a), int64.parse(a))
func parse2(a: float) -> (float?, int?) = (float.parse("$a"), int.parse("$a"))
func parse3(a: int, b: int64) -> (int?, int64?, int?) = (int.parse("$a"), int64.parse("$b"), int.parse("$b"))
func rem32(a: float32) -> (float32, float32, float32, float32) = (a % 0.1, 0.1 % a, a * 0.1, a + 0.1)
func rem64(a: float) -> (float, float, float) = (a % 0.1, 0.1 % a, a % 3.0)
func text32(a: float32) -> string { let x: float32 = 0.1; return "$x ${a * 0.1} ${float(x)}" }
func to_wide32(a: bool) -> (float, float32) { let x: float32 = if a { 0.1 } else { 0.7 }; return (float(x), x) }
func const_wide() -> float { let x: float32 = 0.1; return float(x) }
func set32(a: float32) -> (Set<float32>, bool, bool) { var s: Set<float32> = [0.1, 0.3]; s.insert(a); return (s, s.contains(0.1), s.insert(0.3)) }
func map32(a: float32) -> (Map<float32, int>, int?) { var s: Map<float32, int> = [0.1: 1]; s[a] = 2; s[0.7] = 3; return (s, s[0.7]) }
func eq32(a: float32) -> (bool, bool, bool) = (a == 0.1, a < 0.7, a > 0.1 && a < 0.7)
func match32(a: float32) -> int = match a { case 0.1 => 1  case 0.5 => 2  case 0.7..2.5 => 3  case _ => 5 }
func scale32(a: float32, b: px) -> float32 { let k: float32 = 16777217.0; return a * k }
func json32() -> string { let x: List<float32> = [0.1, 0.7, 1e10, 3.4e38]; return json.encode(x) }
func cmp32c(a: float32) -> (bool, bool, bool, bool) = (a <= 0.1, a >= 0.1, a != 0.1, a > 0.7)
func tup32(a: float32) -> bool { let t: (float32, float32, int) = (0.1, a, 1); let u: (float32, float32, int) = (a, 0.1, 1); return t == u }
func big32(a: float) -> (float32, float32) = ((a * 1e30).to_float32(), (a * 1e-40).to_float32())
func assign32c(b: List<float32>, i: int) -> List<float32> { var x = b; x[i] += 0.1; x[i] *= 0.7; x[i] -= 0.3; x[i] %= 0.1; return x }
import std.json
import std.num.{clamp}
import std.style.{rgb}
"#;
