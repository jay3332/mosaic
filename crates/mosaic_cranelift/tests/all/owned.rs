//! Random functions that take apart, change and give away values with owners, often while something else still reads them.
//!
//! The fuzzer predicts what its programs do, so it leaves out what is hard to predict. Here the interpreter is asked, so blocks inside of
//! expressions may change what the rest of the expression reads, loops change what they go over, and any index may be outside.

use crate::common::show::Rng;

const TYPES: &str = r#"
struct Part {
  name: string, tags: List<string>, n: int
  mutating func add(tag: string) -> string { tags.push(tag); name += tag; return name }
  mutating func swap(other: Part) -> Part { let old = self; self = other; return old }
}
struct Tree { left: Tree?, right: Tree?, name: string, more: List<string> }
enum Kind { case empty  case text(string)  case part(Part, List<Part>)  case deep(Kind?, string)  case small(uint8, bool, float) }
func same_part(part: Part) -> Part = part
func maybe_part(part: Part?) -> Part? = part
func maybe_tree(tree: Tree?) -> Tree? = tree
func renamed(part: Part, name: string) -> Part = part.with(name: name + part.name)
func tagged(part: Part, tag: string) -> Part { var p = part; p.tags.push(tag); return p }
func both(a: List<string>, b: List<string>) -> List<string> { var all = a; for x in b { all.push(x) }; return all }
func pick(a: string, b: string, first: bool) -> string = if first { a } else { b }
func height(tree: Tree?) -> int = if let t = tree { 1 + max(height(t.left), height(t.right)) } else { 0 }
func named(tree: Tree?) -> string = if let t = tree { t.name } else { "no tree" }
func counted(kind: Kind) -> int = match kind { case empty => 0  case text(s) => s.count  case part(p, ps) => p.n % 100 + ps.count  case deep(k, s) => s.count + (if k == none { 1 } else { 2 })  case small(b, _, _) => int(b) }
func inner(kind: Kind) -> Kind? = match kind { case deep(k, _) => k  case _ => none }
func first_name(parts: List<Part>) -> string? { let part = parts.first?; return part.name }
func maybe(text: string, some: bool) -> string? = if some { text } else { none }
func short(text: string) -> string = if text.count > 12 { text.slice(0, 12) } else { text }
"#;

/// The types that variables have, with a letter for each. Three of each are there.
const ALL: [(char, &str); 12] = [
    ('s', "string"),
    ('l', "List<string>"),
    ('p', "Part"),
    ('q', "List<Part>"),
    ('m', "Map<string, Part>"),
    ('o', "Part?"),
    ('t', "Tree?"),
    ('k', "Kind"),
    ('n', "int"),
    ('g', "List<List<string>>"),
    ('u', "(string, Part?)"),
    ('z', "Set<string>"),
];

struct Maker {
    rng: Rng,
    /// Names that can be read only, with the letters of their types.
    lets: Vec<(char, String)>,
    count: usize,
    loops: u32,
}

/// A program with this many functions.
pub fn program(seed: u64, functions: usize) -> String {
    let mut maker = Maker {
        rng: Rng(seed),
        lets: Vec::new(),
        count: 0,
        loops: 0,
    };
    let mut out = TYPES.to_owned();
    for i in 0..functions {
        out += &maker.function(&format!("seed{seed}_{i}"));
    }
    out
}

impl Maker {
    fn below(&mut self, n: usize) -> usize {
        self.rng.below(n)
    }

    fn function(&mut self, name: &str) -> String {
        let params: Vec<String> = ALL
            .iter()
            // The interpreter's tests make no random sets.
            .filter(|(letter, _)| *letter != 'z')
            .flat_map(|(letter, ty)| [format!("{letter}0: {ty}"), format!("{letter}1: {ty}")])
            .collect();
        let results: Vec<&str> = ALL.iter().map(|(_, ty)| *ty).collect();
        let mut out = format!(
            "func {name}({}) -> ({}, string) {{\n",
            params.join(", "),
            results.join(", ")
        );
        out += "  let z0 = Set.from(l0)\n  let z1 = Set.from(l1)\n";
        for (letter, _) in ALL {
            out += &format!("  var {letter} = {letter}0\n");
            self.lets
                .extend([0, 1].map(|n| (letter, format!("{letter}{n}"))));
        }
        out += "  var out = \"\"\n";
        for _ in 0..3 + self.below(8) {
            out += &format!("  {}\n", self.stmt(3));
        }
        let names: Vec<String> = ALL.iter().map(|(letter, _)| letter.to_string()).collect();
        out += &format!("  return ({}, out)\n}}\n", names.join(", "));
        self.lets.clear();
        out.replace("RESULT", &format!("({}, out)", names.join(", ")))
    }

    fn name(&mut self) -> String {
        self.count += 1;
        format!("x{}", self.count)
    }

    /// Some statements in braces. What they name is gone after them.
    fn block(&mut self, depth: u32, names: &[(char, &str)], last: Option<char>) -> String {
        let known = self.lets.len();
        self.lets.extend(
            names
                .iter()
                .map(|(letter, name)| (*letter, (*name).to_owned())),
        );
        let mut out = "{ ".to_owned();
        for _ in 0..self.below(3) + usize::from(last.is_none()) {
            out += &self.stmt(depth.saturating_sub(1));
            out += "; ";
        }
        if let Some(letter) = last {
            out += &self.expr(letter, depth.saturating_sub(1));
        }
        self.lets.truncate(known);
        out + " }"
    }

    /// The body of a loop, which stops before the values get large.
    fn turn(&mut self, depth: u32, names: &[(char, &str)]) -> String {
        self.loops += 1;
        let body = self.block(depth, names, None);
        self.loops -= 1;
        let full = "s.count + out.count > 90 || l.count + q.count + m.count + g.count + z.count > 20 || p.tags.count > 20 || height(t) > 5";
        format!("{{ if {full} {{ break }}; {}", &body[2..])
    }

    fn stmt(&mut self, depth: u32) -> String {
        if depth == 0 || self.below(3) == 0 {
            return self.change(depth);
        }
        let d = depth - 1;
        let (x, y) = (self.name(), self.name());
        match self.below(20) {
            0 => {
                let (list, body) = (self.expr('l', d), self.turn(d, &[('s', &x)]));
                format!("for {x} in {list} {body}")
            }
            1 => {
                let (list, body) = (self.expr('q', d), self.turn(d, &[('p', &x)]));
                format!("for {x} in {list} {body}")
            }
            2 => {
                let map = self.expr('m', d);
                let body = self.turn(d, &[('s', &x), ('p', &y)]);
                format!("for ({x}, {y}) in {map} {body}")
            }
            3 => {
                let (end, body) = (self.below(4), self.turn(d, &[('n', &x)]));
                format!("for {x} in 0..{end} {body}")
            }
            4 => {
                let (text, body) = (self.expr('s', d), self.turn(d, &[]));
                format!("for {x} in {text} {{ out += \"${x}\"; {}", &body[2..])
            }
            5 | 6 => {
                let (part, one) = (self.expr('o', d), self.block(d, &[('p', &x)], None));
                let other = self.block(d, &[], None);
                format!("if let {x} = {part} {one} else {other}")
            }
            7 => {
                let (tree, one) = (self.expr('t', d), self.name());
                let known = self.lets.len();
                self.lets.push(('t', format!("{one}.left")));
                self.lets.push(('s', format!("{one}.name")));
                self.lets.push(('l', format!("{one}.more")));
                let body = self.block(d, &[], None);
                self.lets.truncate(known);
                format!("if let {one} = {tree} {body}")
            }
            8 | 9 => {
                let (kind, when) = (self.expr('k', d), self.expr('b', 0));
                let text = self.block(d, &[('s', &x)], None);
                let part = self.block(d, &[('p', &x), ('q', &y)], None);
                let nested = self.block(d, &[('s', &x), ('s', &y)], None);
                let deep = self.block(d, &[('s', &y)], None);
                let other = self.block(d, &[], None);
                format!(
                    "match {kind} {{ case text({x}) {text}  case part({x}, {y}) if {when} {part}  \
                     case deep(.text({x}), {y}) if {y} != {x} {nested}  case deep(_, {y}) {deep}  case _ {other} }}"
                )
            }
            10 => {
                let (condition, one) = (self.expr('b', d), self.block(d, &[], None));
                let other = self.block(d, &[], None);
                format!("if {condition} {one} else {other}")
            }
            11 => {
                let letter = ALL[self.below(ALL.len())].0;
                let value = self.expr(letter, d);
                let word = ["let", "var"][self.below(2)];
                // Inside of a block, it ends with it.
                self.lets.push((letter, x.clone()));
                format!("{word} {x} = {value}")
            }
            12 => format!("defer {}", self.change(0)),
            13 if self.loops > 0 => {
                let word = ["break", "continue"][self.below(2)];
                format!("if {} {{ {word} }}", self.expr('b', d))
            }
            14 => {
                let body = self.turn(d, &[('s', &x)]);
                format!("while let {x} = l.pop() {body}")
            }
            15 => format!("if {} {{ return RESULT }}", self.expr('b', d)),
            16 => {
                let (list, body) = (self.expr('g', d), self.turn(d, &[('l', &x)]));
                format!("for {x} in {list} {body}")
            }
            17 => {
                let (set, body) = (self.expr('z', d), self.turn(d, &[('s', &x)]));
                format!("for {x} in {set} {body}")
            }
            18 => {
                let (text, more) = (self.expr('s', 0), self.change(d));
                let part = self.expr('p', 0);
                format!(
                    "let {x} = {text}; let {y} = (a: string) => a + {x} + {part}.name; {more}; out += short({y}({}))",
                    self.expr('s', d)
                )
            }
            _ => format!("out += short({})", self.expr('s', depth)),
        }
    }

    /// An index that is mostly inside.
    fn index(&mut self, list: &str) -> String {
        let n = self.expr('n', 0);
        match self.below(9) {
            0 => n,
            1 => "0".to_owned(),
            _ => format!("{n}.modulo(max({list}.count, 1))"),
        }
    }

    /// A place with this type.
    fn place(&mut self, letter: char) -> String {
        if self.below(3) == 0 {
            return letter.to_string();
        }
        match letter {
            's' => match self.below(7) {
                0 => format!("l[{}]", self.index("l")),
                5 => "u.0".to_owned(),
                6 => {
                    let i = self.index("g");
                    let list = format!("g[{i}]");
                    format!("{list}[{}]", self.index(&list))
                }
                1 => "p.name".to_owned(),
                2 => format!("p.tags[{}]", self.index("p.tags")),
                3 => format!("q[{}].name", self.index("q")),
                _ => "out".to_owned(),
            },
            'o' => "u.1".to_owned(),
            'l' => match self.below(4) {
                0 => "p.tags".to_owned(),
                1 => format!("g[{}]", self.index("g")),
                _ => format!("q[{}].tags", self.index("q")),
            },
            'p' => format!("q[{}]", self.index("q")),
            'n' => match self.below(2) {
                0 => "p.n".to_owned(),
                _ => format!("q[{}].n", self.index("q")),
            },
            _ => letter.to_string(),
        }
    }

    /// Changes something.
    fn change(&mut self, depth: u32) -> String {
        let d = depth.saturating_sub(1);
        match self.below(26) {
            0..=4 => {
                let letter = ALL[self.below(ALL.len())].0;
                format!("{} = {}", self.place(letter), self.expr(letter, depth))
            }
            5 | 6 => format!("{} += {}", self.place('s'), self.expr('s', depth)),
            7 => {
                let place = self.place('s');
                let more = self.expr('s', d);
                format!(
                    "{place} = \"${{{place}}}{}${{{more}}}\"",
                    ["", "-"][self.below(2)]
                )
            }
            8 => format!(
                "{} = ({}).wrapping_add({})",
                self.place('n'),
                self.expr('n', d),
                self.expr('n', d)
            ),
            9 | 10 => format!("{}.push({})", self.place('l'), self.expr('s', depth)),
            11 => format!("q.push({})", self.expr('p', depth)),
            12 => format!("m[{}] = {}", self.expr('s', d), self.expr('p', d)),
            13 => format!("m.remove({})", self.expr('s', d)),
            14 => match self.below(4) {
                0 => format!("m[{}]?.name += {}", self.expr('s', d), self.expr('s', d)),
                1 => format!("m[{}]?.tags.push({})", self.expr('s', d), self.expr('s', d)),
                2 => format!("o?.tags.push({})", self.expr('s', d)),
                _ => format!("o?.name = {}", self.expr('s', d)),
            },
            15 => match self.below(5) {
                0 => format!("t?.left = {}", self.expr('t', d)),
                1 => format!("t?.right = {}", self.expr('t', d)),
                2 => format!("t?.left?.name += {}", self.expr('s', d)),
                3 => format!("t?.more.push({})", self.expr('s', d)),
                _ => "t = t?.left".to_owned(),
            },
            16 => {
                let list = self.place('l');
                format!(
                    "if {list}.count > 0 {{ {list}.remove(at: {}) }}",
                    self.index(&list)
                )
            }
            17 => {
                let list = self.place('l');
                format!(
                    "{list}.insert({}, at: {})",
                    self.expr('s', d),
                    self.index(&list)
                )
            }
            18 => {
                let (i, j) = (self.index("q"), self.index("q"));
                format!("if q.count > 0 {{ q[{i}].tags = q[{j}].tags; q[{j}] = q[{i}] }}")
            }
            19 => "q.pop()".to_owned(),
            20 => format!("g.push({})", self.expr('l', d)),
            21 => format!("z.insert({})", self.expr('s', d)),
            22 => format!("z.remove({})", self.expr('s', d)),
            23 => format!(
                "out += short({}.add({}))",
                self.place('p'),
                self.expr('s', d)
            ),
            24 => format!(
                "out += short({}.swap({}).name)",
                self.place('p'),
                self.expr('p', d)
            ),
            _ => {
                let (a, b) = (self.name(), self.name());
                format!(
                    "if g.count < 99 {{ let ({a}, {b}) = {}; u = ({b}?.name ?? {a}, {b}) }}",
                    self.expr('u', d)
                )
            }
        }
    }

    /// An expression with this type: a letter of [`ALL`], or `b` for a condition.
    fn expr(&mut self, letter: char, depth: u32) -> String {
        if letter == 'b' {
            return match self.below(6) {
                0 => format!("{} == {}", self.expr('s', 0), self.expr('s', depth / 2)),
                1 => format!("{} < {}", self.expr('s', 0), self.expr('s', depth / 2)),
                2 => format!("o == {}", self.expr('o', depth / 2)),
                3 => format!("l == {}", self.expr('l', depth / 2)),
                4 => format!("k is .deep && {} > 1", self.expr('n', depth / 2)),
                _ => format!("{} % 2 == 0", self.expr('n', 0)),
            };
        }
        if depth == 0 || self.below(4) == 0 {
            let known: Vec<String> = self
                .lets
                .iter()
                .filter(|l| l.0 == letter)
                .map(|l| l.1.clone())
                .collect();
            return match self.below(3) {
                0 => known[self.below(known.len())].clone(),
                _ => letter.to_string(),
            };
        }
        let d = depth - 1;
        match self.below(8) {
            0 | 1 => {
                return format!(
                    "(match 0 {{ case _ {} }})",
                    self.block(d, &[], Some(letter))
                );
            }
            2 => {
                let condition = self.expr('b', d);
                let (one, other) = (
                    self.block(d, &[], Some(letter)),
                    self.block(d, &[], Some(letter)),
                );
                return format!("(if {condition} {one} else {other})");
            }
            _ => {}
        }
        let e = |me: &mut Self, letter| me.expr(letter, d);
        match letter {
            's' => match self.below(21) {
                0 | 1 => format!("(\"${{{}}}${{{}}}\")", e(self, 's'), e(self, 's')),
                2 => format!("(\"<${{{}}}>${{{}}}\")", e(self, 's'), e(self, 'n')),
                3 => format!("({} + {})", e(self, 's'), e(self, 's')),
                4 => format!("({}.name)", e(self, 'p')),
                5 => format!("({}?.name ?? {})", e(self, 'o'), e(self, 's')),
                6 => format!("({}.last ?? {})", e(self, 'l'), e(self, 's')),
                7 => format!("l[{}]", self.index("l")),
                8 => format!("q[{}].name", self.index("q")),
                9 => format!("pick({}, {}, {})", e(self, 's'), e(self, 's'), e(self, 'b')),
                10 => format!("named({})", e(self, 't')),
                11 => format!("(l.pop() ?? {})", e(self, 's')),
                12 => format!("(m[{}]?.tags.first ?? {})", e(self, 's'), e(self, 's')),
                13 => format!("(m.remove({})?.name ?? {})", e(self, 's'), e(self, 's')),
                16 => format!("({}.0)", e(self, 'u')),
                17 => {
                    format!("({}.first ?? {}).last ?? \"-\"", e(self, 'g'), e(self, 'l'))
                        .replacen('(', "((", 1)
                        + ")"
                }
                18 => format!(
                    "(maybe({}, {}) ?? {})",
                    e(self, 's'),
                    e(self, 'b'),
                    e(self, 's')
                ),
                19 => format!("{}.add({})", self.place('p'), e(self, 's')),
                14 => format!(
                    "(first_name({}) ?? \"{}\")",
                    e(self, 'q'),
                    ["", "é", "none at all"][self.below(3)]
                ),
                _ => format!("p.tags[{}]", self.index("p.tags")),
            },
            'l' => match self.below(12) {
                9 => format!("({}.to_list())", e(self, 'z')),
                10 => format!("({}.flat_map(x => x))", e(self, 'g')),
                11 => format!("({}.last ?? {})", e(self, 'g'), e(self, 'l')),
                0 => format!("[{}, {}]", e(self, 's'), e(self, 's')),
                1 => format!("both({}, {})", e(self, 'l'), e(self, 'l')),
                2 => format!("({}.tags)", e(self, 'p')),
                3 => format!("({}.map(x => x + {}))", e(self, 'l'), self.expr('s', 0)),
                4 => format!("({}.filter(x => x != {}))", e(self, 'l'), self.expr('s', 0)),
                5 => format!("({}.concat({}))", e(self, 'l'), e(self, 'l')),
                6 => format!("({}.sorted())", e(self, 'l')),
                7 => format!("(m[{}]?.tags ?? {})", e(self, 's'), e(self, 'l')),
                _ => format!("({}.map(x => x.name))", e(self, 'q')),
            },
            'p' => match self.below(10) {
                8 => format!("{}.swap({})", self.place('p'), e(self, 'p')),
                9 => format!("({}.1 ?? {})", e(self, 'u'), e(self, 'p')),
                0 => format!("Part({}, {}, {})", e(self, 's'), e(self, 'l'), e(self, 'n')),
                1 => format!("same_part({})", e(self, 'p')),
                2 => format!("renamed({}, {})", e(self, 'p'), e(self, 's')),
                3 => format!("tagged({}, {})", e(self, 'p'), e(self, 's')),
                4 => format!("({}.with(tags: {}))", e(self, 'p'), e(self, 'l')),
                5 => format!("({} ?? {})", e(self, 'o'), e(self, 'p')),
                6 => format!("(q.pop() ?? {})", e(self, 'p')),
                _ => format!("q[{}]", self.index("q")),
            },
            'q' => match self.below(5) {
                0 => format!("[{}, {}]", e(self, 'p'), e(self, 'p')),
                1 => format!("({}.sorted(by: x => x.name))", e(self, 'q')),
                2 => format!("({}.values)", e(self, 'm')),
                3 => format!(
                    "({}.map(x => renamed(x, {})))",
                    e(self, 'q'),
                    self.expr('s', 0)
                ),
                _ => format!("({}.concat([{}]))", e(self, 'q'), e(self, 'p')),
            },
            'm' => match self.below(3) {
                0 => format!(
                    "[{}: {}, \"key\": {}]",
                    e(self, 's'),
                    e(self, 'p'),
                    e(self, 'p')
                ),
                _ => "m".to_owned(),
            },
            'o' => match self.below(6) {
                0 => "maybe_part(none)".to_owned(),
                1 => format!("({}.last)", e(self, 'q')),
                2 => format!("m[{}]", e(self, 's')),
                3 => format!("m.remove({})", e(self, 's')),
                4 => format!(
                    "({}.find(x => x.name != {}))",
                    e(self, 'q'),
                    self.expr('s', 0)
                ),
                _ => format!("maybe_part({})", e(self, 'p')),
            },
            't' => match self.below(4) {
                0 => {
                    let (left, right) = (e(self, 't'), e(self, 't'));
                    format!(
                        "maybe_tree(Tree({left}, {right}, {}, {}))",
                        e(self, 's'),
                        e(self, 'l')
                    )
                }
                1 => format!("({}?.left)", e(self, 't')),
                2 => format!(
                    "maybe_tree(Tree(left: {}, right: none, name: {}, more: []))",
                    e(self, 't'),
                    e(self, 's')
                ),
                _ => "maybe_tree(none)".to_owned(),
            },
            'g' => match self.below(4) {
                0 => format!("[{}, {}]", e(self, 'l'), e(self, 'l')),
                1 => format!("({}.map(x => x.tags))", e(self, 'q')),
                2 => format!(
                    "({}.map(x => both(x, {})))",
                    e(self, 'g'),
                    self.expr('l', 0)
                ),
                _ => format!("({}.concat([{}]))", e(self, 'g'), e(self, 'l')),
            },
            'u' => format!("({}, {})", e(self, 's'), e(self, 'o')),
            'z' => match self.below(2) {
                0 => format!("Set.from({})", e(self, 'l')),
                _ => format!(
                    "Set.from({}.to_list().concat({}))",
                    e(self, 'z'),
                    e(self, 'l')
                ),
            },
            'k' => match self.below(6) {
                0 => format!("Kind.text({})", e(self, 's')),
                1 => format!("Kind.part({}, {})", e(self, 'p'), e(self, 'q')),
                2 | 3 => format!("Kind.deep({}, {})", e(self, 'k'), e(self, 's')),
                4 => format!("(inner({}) ?? {})", e(self, 'k'), e(self, 'k')),
                _ => format!("Kind.small({}, {}, 0.5)", self.below(200), e(self, 'b')),
            },
            _ => match self.below(6) {
                0 => format!("({}.count)", e(self, 's')),
                1 => format!("({}.count)", e(self, 'l')),
                2 => format!("({}.n)", e(self, 'p')),
                3 => format!("counted({})", e(self, 'k')),
                4 => format!("({} % 7 + {} % 5)", e(self, 'n'), e(self, 'n')),
                _ => self.below(9).to_string(),
            },
        }
    }
}
