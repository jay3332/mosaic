//! Calls and values that are deeper than the stack is. They end with a stop or a value, and never with a signal.

use crate::common::{End, run};
use crate::small::program;

const SOURCE: &str = r#"
struct Node { next: Node?, name: string, n: int }
struct Kids { all: List<Kids>, name: string }
struct Keyed { all: Map<string, Keyed>, other: Set<int> }
enum Chain { case end  case more(Chain, string)  case two(a: Chain?, b: int, c: Chain) }
struct Large { a: float, b: float, c: float, d: float, e: float, f: float, g: float, h: float, text: string }

func call(n: int) -> int = if n == 0 { 0 } else { 1 + call(n - 1) }
func calls() -> int = call(100000000)
func even(n: int) -> bool = if n == 0 { true } else { !odd(n - 1) }
func odd(n: int) -> bool = if n == 0 { false } else { !even(n - 1) }
func by_two() -> bool = even(100000000)

func with_text(n: int, text: string) -> string { let more = "$text$n"; if n == 0 { return more }; return with_text(n - 1, text) + more.slice(0, 1) }
func texts() -> int = with_text(100000000, "a").count

func large(n: int, x: Large) -> Large { var y = x; y.a += 1.0; y.text += "a"; if y.text.count > 9 { y.text = "" }; let z = large(n - 1, y); return if n < 0 { x } else { z } }
func larges() -> string = large(100000000, Large(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, "t")).text

func by_function(n: int, f: (int) -> int) -> int = f(n)
func through(n: int) -> int = if n == 0 { 0 } else { by_function(n - 1, x => through(x) + 1) }
func functions() -> int = through(100000000)
func chained() -> int { var f = (x: int) => x; for i in 0..<300000 { let g = f; f = x => g(x) + i % 2 }; return f(1) }
func in_map(n: int) -> int = [n - 1].map(x => if x == 0 { 1 } else { in_map(x) + 1 }).sum()
func maps() -> int = in_map(100000000)
func in_fold(n: int) -> int = [n, n].fold(0, (a, x) => if a > 0 { a } else { in_fold(x - 1) })
func folds() -> int = in_fold(100000000)
func in_sort(n: int) -> int = [3, 1, 2].sorted(by: x => x + in_sort(n - 1)).count
func sorts() -> int = in_sort(100000000)

func nodes(n: int) -> Node { var node = Node(none, "end", 0); for i in 0..<n { node = Node(node, "a", i % 10) }; return node }
func dropped() -> int = nodes(300000).n
func equal_nodes() -> bool = nodes(300000) == nodes(300000)
func node_text() -> int = json.encode(nodes(300000)).count
func node_key() -> int { var all: Set<Node> = []; all.insert(nodes(300000)); all.insert(nodes(3)); return all.count }
func shared_nodes() -> int { let a = nodes(300000); var b = a; b.next?.next?.name = "b"; b.next = none; return a.n + b.n }
func last_name(node: Node) -> string = if let next = node.next { last_name(next) } else { node.name }
func last() -> string = last_name(nodes(300000))
func renamed(node: Node) -> Node = node.with(next: if let next = node.next { renamed(next) } else { none }, name: node.name + "b")
func all_renamed() -> string = renamed(nodes(300000)).name

func chain(n: int) -> Chain { var all = Chain.end; for i in 0..<n { all = if i % 3 == 0 { Chain.two(a: none, b: i, c: all) } else { Chain.more(all, "$i") } }; return all }
func count(all: Chain) -> int = match all { case end => 0  case more(rest, s) => count(rest) + s.count  case two(a, b, c) => count(c) + b % 2 }
func counted() -> int = count(chain(300000))
func equal_chains() -> bool = chain(300000) == chain(300000)
func other_chains() -> bool = chain(300000) != chain(3)
func emptied() -> int { var all = chain(300000); var n = 0; while let .more(rest, _) = all { all = rest; n += 1 }; return n }

func kids(n: int) -> Kids { var all = Kids([], "a"); for i in 0..<n { all = Kids([all, Kids([], "b")], "c") }; return all }
func kid_names(kids: Kids) -> string = kids.all.fold(kids.name, (text, kid) => text + kid_names(kid).slice(0, 1))
func names() -> int = kid_names(kids(300000)).count
func equal_kids() -> bool = kids(300000) == kids(300000)
func kids_text() -> int = json.encode(kids(300000)).count
func keyed(n: int) -> Keyed { var all = Keyed([:], []); for i in 0..<n { all = Keyed(["k": all], [i]) }; return all }
func equal_keyed() -> bool = keyed(300000) == keyed(300000)
func json_at(n: int, kids: Kids, text: string, x: Large) -> float {
  let y = x.with(a: x.a + 1.0, text: x.text)
  let is_turn = n % 40 == 0
  let more = if is_turn { match json.decode<Kids>(text) { case ok(k) => k.all.count  case error(_) => 100 } } else { 0 }
  let written = if is_turn { json.encode(kids).count } else { 0 }
  let z = json_at(n - 1, kids, text, y)
  return z + y.b + float(written + more)
}
func json_everywhere() -> float { let deep = kids(490); return json_at(1000000, deep, json.encode(deep), Large(1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, "t")) }
func read_deep() -> int = match json.decode<Kids>("{\"name\": \"\", \"all\": [".repeated(200000)) { case ok(k) => k.all.count  case error(e) => e.message.count }
import std.json
"#;

#[test]
fn ends_without_a_signal() {
    let (project, program, funcs) = program(SOURCE);
    let all = run(&program, project.sources(), &funcs);
    for (func, ran) in funcs.iter().zip(all) {
        let name = program.funcs[*func].name;
        let ran = ran.unwrap_or_else(|what| panic!("{name} needs {what}"));
        println!("{name}: {:?}", ran.end);
        let is_right = match &ran.end {
            End::Value(_) => true,
            End::Stop { code, .. } => code == "program.too_deep",
            End::Broken(_) => false,
        };
        assert!(is_right, "{name}: {ran:?}");
    }
}
