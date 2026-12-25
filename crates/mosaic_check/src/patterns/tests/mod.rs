//! Golden cases. Random patterns against trying every value are in `random`, and matches with many arms in `large`.

mod large;
mod random;

use mosaic_base::FileId;
use mosaic_syntax::ast;

use super::*;

/// A type of these tests, by its position in [`Types`].
type Ty = usize;

#[derive(Clone, Debug)]
enum Def {
    /// Names with payloads.
    Enum(Vec<(&'static str, Vec<Ty>)>),
    Optional(Ty),
    Bool,
    Tuple(Vec<Ty>),
    Int(i128, i128),
    Char,
    Float(&'static str),
    Bytes,
    Text,
    Color,
    Struct,
}

struct Types(Vec<Def>);

impl Shapes<Ty> for Types {
    fn shape(&mut self, ty: Ty) -> Shape<Ty> {
        match &self.0[ty] {
            Def::Enum(cases) => Shape::Enum(
                cases
                    .iter()
                    .map(|(name, payload)| Case {
                        name: (*name).into(),
                        payload: payload.iter().map(|ty| (None, *ty)).collect(),
                    })
                    .collect(),
            ),
            Def::Optional(of) => Shape::Optional(*of),
            Def::Bool => Shape::Bool,
            Def::Tuple(parts) => Shape::Tuple(parts.clone()),
            Def::Int(low, high) => Shape::Int(*low, *high),
            Def::Char => Shape::Char,
            Def::Float(unit) => Shape::Float(unit),
            Def::Bytes => Shape::Bytes,
            Def::Text => Shape::Text,
            Def::Color => Shape::Color,
            Def::Struct => Shape::Opaque,
        }
    }
}

impl Types {
    /// Parses `match x { case … }` with these arms, one in each line, which can have a guard.
    fn arms(&self, ty: Ty, arms: &str) -> Vec<Arm> {
        let mut source = String::from("func f() = match x {\n");
        for arm in arms.lines().map(str::trim).filter(|arm| !arm.is_empty()) {
            source.push_str(&format!("  case {arm} => 0\n"));
        }
        source.push_str("}\n");
        let parsed = mosaic_syntax::parse(FileId(0), &source);
        assert!(
            parsed.diagnostics.is_empty(),
            "{source}\n{:?}",
            parsed.diagnostics
        );
        let ast::ItemKind::Func(function) = &parsed.module.items[0].kind else {
            panic!("not a function");
        };
        let Some(ast::FuncBody::Expr(body)) = &function.body else {
            panic!("not an expression");
        };
        let ast::ExprKind::Match(matching) = &body.kind else {
            panic!("not a match");
        };
        matching
            .arms
            .iter()
            .map(|arm| Arm {
                pattern: self.resolve(ty, &arm.pattern, true),
                guarded: arm.guard.is_some(),
            })
            .collect()
    }

    /// What the checker does with a pattern, without its errors.
    fn resolve(&self, ty: Ty, pattern: &ast::Pattern, top: bool) -> Pat {
        let make = |kind| Pat::new(pattern.span, kind);
        if let ast::PatternKind::Or(all) = &pattern.kind {
            let all = all.iter().map(|one| self.resolve(ty, one, top)).collect();
            return make(PatKind::Or(all));
        }
        if let ast::PatternKind::Any = &pattern.kind {
            return make(PatKind::Any);
        }
        if let Def::Optional(of) = &self.0[ty] {
            return match &pattern.kind {
                ast::PatternKind::Literal(e) if matches!(e.kind, ast::ExprKind::None) => {
                    make(PatKind::None)
                }
                ast::PatternKind::Name(_) if !top => make(PatKind::Any),
                _ => make(PatKind::Some(Box::new(self.resolve(*of, pattern, top)))),
            };
        }
        let case = |wanted: &str, parts: Option<&Vec<ast::Pattern>>| {
            let Def::Enum(cases) = &self.0[ty] else {
                return None;
            };
            let at = cases.iter().position(|(name, _)| *name == wanted)?;
            let parts = parts.map(|parts| {
                let types = &cases[at].1;
                assert_eq!(types.len(), parts.len());
                let parts = parts.iter().zip(types);
                parts
                    .map(|(part, ty)| self.resolve(*ty, part, false))
                    .collect()
            });
            Some(make(PatKind::Case(at as u32, parts)))
        };
        match &pattern.kind {
            ast::PatternKind::Name(name) => {
                case(name.as_str(), None).unwrap_or_else(|| make(PatKind::Any))
            }
            ast::PatternKind::Case { name, args, .. } => {
                case(name.name.as_str(), args.as_ref()).unwrap()
            }
            ast::PatternKind::Tuple(parts) => {
                let Def::Tuple(types) = &self.0[ty] else {
                    panic!("not a tuple");
                };
                let parts = parts.iter().zip(types);
                make(PatKind::Tuple(
                    parts
                        .map(|(part, ty)| self.resolve(*ty, part, false))
                        .collect(),
                ))
            }
            ast::PatternKind::Literal(e) => make(match literal(e) {
                Literal::Whole(value) if matches!(self.0[ty], Def::Float(_)) => {
                    PatKind::Float(value as f64)
                }
                Literal::Whole(value) => PatKind::Whole(value),
                Literal::Float(value) => PatKind::Float(value),
                Literal::Bool(value) => PatKind::Bool(value),
                Literal::Text(text) => PatKind::Literal(text.as_str().into()),
            }),
            ast::PatternKind::Range {
                exclusive,
                start,
                end,
            } => make(match (literal(start), literal(end)) {
                (Literal::Whole(start), Literal::Whole(end))
                    if !matches!(self.0[ty], Def::Float(_)) =>
                {
                    PatKind::WholeRange(start, end - i128::from(*exclusive))
                }
                (start, end) => PatKind::FloatRange {
                    start: start.float(),
                    end: end.float(),
                    exclusive: *exclusive,
                },
            }),
            other => panic!("{other:?}"),
        }
    }

    fn check(&mut self, ty: Ty, arms: &str) -> Coverage {
        let arms = self.arms(ty, arms);
        check(self, ty, &arms)
    }

    fn missing(&mut self, ty: Ty, arms: &str) -> Vec<String> {
        let coverage = self.check(ty, arms);
        assert!(!coverage.more);
        // They have to be patterns, and to complete the match.
        let mut all = self.arms(ty, arms);
        for missing in &coverage.missing {
            all.extend(self.arms(ty, &missing.pattern));
        }
        assert_eq!(check(self, ty, &all).missing, [], "{arms}");
        coverage
            .missing
            .into_iter()
            .map(|missing| missing.pattern)
            .collect()
    }

    fn examples(&mut self, ty: Ty, arms: &str) -> Vec<String> {
        let coverage = self.check(ty, arms);
        coverage
            .missing
            .into_iter()
            .map(|missing| missing.example)
            .collect()
    }
}

enum Literal {
    Whole(i128),
    Float(f64),
    Bool(bool),
    Text(String),
}

impl Literal {
    fn float(self) -> f64 {
        match self {
            Self::Whole(value) => value as f64,
            Self::Float(value) => value,
            _ => panic!("not a number"),
        }
    }
}

fn literal(e: &ast::Expr) -> Literal {
    match &e.kind {
        ast::ExprKind::Number(number) => {
            let factor = match number.unit {
                Some(ast::Unit::Kb) => 1000,
                Some(ast::Unit::Mb) => 1_000_000,
                Some(ast::Unit::Gb) => 1_000_000_000,
                _ => 1,
            };
            match number.value {
                ast::NumberValue::Int(value) => Literal::Whole(i128::from(value) * factor),
                ast::NumberValue::Float(value) if factor > 1 => {
                    Literal::Whole((value * factor as f64).round() as i128)
                }
                ast::NumberValue::Float(value) => Literal::Float(value),
            }
        }
        ast::ExprKind::Unary(ast::UnaryOp::Neg, of) => match literal(of) {
            Literal::Whole(value) => Literal::Whole(-value),
            other => Literal::Float(-other.float()),
        },
        ast::ExprKind::Bool(value) => Literal::Bool(*value),
        ast::ExprKind::Char(c) => Literal::Whole(u32::from(*c).into()),
        ast::ExprKind::Str(parts) => match &parts[..] {
            [] => Literal::Text("\"\"".into()),
            [ast::StrPart::Text(text)] => Literal::Text(format!("{text:?}")),
            _ => panic!("not a literal"),
        },
        ast::ExprKind::Color(color) => Literal::Text(format!("#{color:08x}")),
        other => panic!("{other:?}"),
    }
}

/// Types for the golden cases: see the comments.
fn types() -> Types {
    Types(vec![
        // enum Load { case idle  case loading  case ready(int)  case failed(Error) }
        Def::Enum(vec![
            ("idle", vec![]),
            ("loading", vec![]),
            ("ready", vec![INT]),
            ("failed", vec![ERROR]),
        ]),
        // enum Error { case offline  case timeout  case server(int, string) }
        Def::Enum(vec![
            ("offline", vec![]),
            ("timeout", vec![]),
            ("server", vec![INT, TEXT]),
        ]),
        Def::Int(i32::MIN.into(), i32::MAX.into()),
        Def::Text,
        Def::Optional(LOAD),
        Def::Bool,
        Def::Tuple(vec![BOOL, ERROR]),
        Def::Int(0, 255),
        Def::Float(""),
        Def::Float("px"),
        Def::Char,
        Def::Bytes,
        Def::Struct,
        Def::Optional(STRUCT),
        Def::Tuple(vec![OPTIONAL, BOOL]),
        // enum Never {}
        Def::Enum(vec![]),
        // enum Result { case ok(int)  case failed(Never) }
        Def::Enum(vec![("ok", vec![INT]), ("failed", vec![NEVER])]),
        // enum Tree { case leaf  case node(Tree, bool, Tree) }
        Def::Enum(vec![("leaf", vec![]), ("node", vec![TREE, BOOL, TREE])]),
        // enum Endless { case more(Endless) }
        Def::Enum(vec![("more", vec![ENDLESS])]),
        Def::Color,
    ])
}

const LOAD: Ty = 0;
const ERROR: Ty = 1;
const INT: Ty = 2;
const TEXT: Ty = 3;
const LOAD_OPTIONAL: Ty = 4;
const BOOL: Ty = 5;
const PAIR: Ty = 6;
const BYTE: Ty = 7;
const FLOAT: Ty = 8;
const PX: Ty = 9;
const CHAR: Ty = 10;
const SIZE: Ty = 11;
const STRUCT: Ty = 12;
const OPTIONAL: Ty = 13;
const OPTIONAL_PAIR: Ty = 14;
const NEVER: Ty = 15;
const RESULT: Ty = 16;
const TREE: Ty = 17;
const ENDLESS: Ty = 18;
const COLOR: Ty = 19;

#[test]
fn complete_matches() {
    let mut types = types();
    for (ty, arms) in [
        (LOAD, "idle\n loading\n ready(n)\n failed(_)"),
        (
            LOAD,
            "idle | loading\n ready\n failed(.offline | .timeout)\n failed(.server(_, _))",
        ),
        (LOAD, "ready(1..5) if a\n _"),
        (
            LOAD_OPTIONAL,
            "none\n idle\n loading | ready(_)\n .failed(e)",
        ),
        (LOAD_OPTIONAL, "ready(1)\n none\n other"),
        (BOOL, "true\n false"),
        (
            PAIR,
            "(true, _)\n (_, .offline)\n (false, .timeout | .server(_, _))",
        ),
        (BYTE, "0..<100\n 100..255"),
        (INT, "0\n n"),
        (OPTIONAL_PAIR, "(none, _)\n (value, true)\n (_, false)"),
        (RESULT, "ok(n)"),
        (NEVER, ""),
        (
            TREE,
            "leaf\n node(.leaf, _, _)\n node(_, true, _)\n node(.node(_, _, _), false, _)",
        ),
    ] {
        let missing = types.missing(ty, arms);
        assert!(missing.is_empty(), "{arms}: {missing:?}");
    }
}

#[test]
fn missing_patterns_are_few_and_general() {
    let mut types = types();
    for (ty, arms, missing) in [
        (LOAD, "idle", &["loading", "ready(_)", "failed(_)"][..]),
        // Without any help, all cases are listed.
        (LOAD, "", &["idle", "loading", "ready(_)", "failed(_)"]),
        (
            LOAD,
            "_ if a",
            &["idle", "loading", "ready(_)", "failed(_)"],
        ),
        (
            LOAD,
            "idle\n loading\n ready(_)\n failed(.offline)",
            &["failed(.timeout | .server(_, _))"],
        ),
        (LOAD, "idle\n loading\n ready(0)\n failed(e)", &["ready(_)"]),
        (
            LOAD_OPTIONAL,
            "idle",
            &["none", "loading", "ready(_)", "failed(_)"],
        ),
        (LOAD_OPTIONAL, "none", &["value"]),
        (LOAD_OPTIONAL, "", &["none", "value"]),
        (LOAD_OPTIONAL, "load", &["none"]),
        (BOOL, "true", &["false"]),
        (
            PAIR,
            "(true, .offline)",
            &["(false, _)", "(true, .timeout | .server(_, _))"],
        ),
        (PAIR, "(true, _)", &["(false, _)"]),
        (PAIR, "(_, .offline)", &["(_, .timeout | .server(_, _))"]),
        (
            PAIR,
            "(_, .server(0, _))",
            &["(_, .offline | .timeout)", "(_, .server(_, _))"],
        ),
        (BYTE, "0..<100", &["100..255"]),
        (BYTE, "1..9\n 11\n 13..255", &["0", "10", "12"]),
        (INT, "0", &["_"]),
        (TEXT, r#""a" | "b""#, &["_"]),
        (STRUCT, "", &["_"]),
        (OPTIONAL_PAIR, "(none, _)", &["_"]),
        (OPTIONAL_PAIR, "(none, true)", &["(none, false)", "_"]),
        (FLOAT, "0..1", &["_"]),
        (PX, "0px..<10px\n 20px", &["_"]),
        (CHAR, "'a'..'z'", &["_"]),
        (SIZE, "1kb", &["_"]),
        (
            TREE,
            "leaf\n node(.leaf, true, _)",
            &["node(.leaf, false, _)", "node(.node(_, _, _), _, _)"],
        ),
        (ENDLESS, "", &["_"]),
    ] {
        assert_eq!(types.missing(ty, arms), missing, "{arms}");
    }
}

#[test]
fn examples_say_what_happens() {
    let mut types = types();
    for (ty, arms, examples) in [
        (INT, "0", &["1"][..]),
        (INT, "0\n 2..5", &["1"]),
        (INT, "-3\n 0..2147483647", &["-2"]),
        (INT, "0..2147483647", &["-1"]),
        (LOAD, "idle | loading | failed(_)\n ready(1)", &["ready(2)"]),
        (
            LOAD,
            "idle | loading | ready(_)\n failed(.offline | .timeout | .server(404, _))",
            &["failed(.server(405, _))"],
        ),
        (FLOAT, "0..1", &["2"]),
        (FLOAT, "0..<1\n 1.5..2", &["1"]),
        (FLOAT, "0..1\n 1.5..2", &["1.1"]),
        (PX, "0px\n 0.5px..8px", &["0.1px"]),
        (CHAR, "'a'..'z'", &["'{'"]),
        (SIZE, "0kb..4kb", &["4.001kb"]),
        (TEXT, r#""a""#, &[r#""other""#]),
        (COLOR, "#ff0000", &["#000000"]),
        (BYTE, "0..<100", &["100"]),
    ] {
        assert_eq!(types.examples(ty, arms), examples, "{arms}");
    }
}

#[test]
fn unreachable_arms() {
    let mut types = types();
    let found = |types: &mut Types, ty, arms| -> Vec<(usize, bool, Option<usize>)> {
        let coverage = types.check(ty, arms);
        let all = coverage.unreachable.iter();
        all.map(|one| (one.arm, one.whole, one.covered_by))
            .collect()
    };
    for (ty, arms, expected) in [
        (LOAD, "_\n idle", &[(1, true, Some(0))][..]),
        (LOAD, "_ if a\n idle\n _", &[]),
        (LOAD, "idle\n idle if a\n _", &[(1, true, Some(0))]),
        (
            LOAD,
            "idle | loading\n ready(_) | loading\n _",
            &[(1, false, Some(0))],
        ),
        (INT, "1..5\n 6..9\n 3..7\n _", &[(2, true, None)]),
        (
            INT,
            "1..5\n 2 | 7 | 4..5\n _",
            &[(1, false, Some(0)), (1, false, Some(0))],
        ),
        (INT, "1 | 2 | 1\n _", &[(0, false, None)]),
        // With a guard, the second alternative gets its own chance.
        (PAIR, "(x, _) | (x, .offline) if x\n _", &[]),
        (BOOL, "true\n false\n _", &[(2, true, None)]),
        (
            LOAD,
            "idle | loading | ready(_)\n failed(.offline | .timeout)\n failed(.timeout | .server(_, _))",
            &[(2, false, Some(1))],
        ),
        // There is no `failed`, so nothing is to blame.
        (RESULT, "ok(n)\n failed(_)", &[(1, true, None)]),
        (
            TEXT,
            r#""a"
            "b"
            "a" | "c"
            _"#,
            &[(2, false, Some(0))],
        ),
        (
            FLOAT,
            "0..1\n 0.5\n 1\n 1..<2\n _",
            &[(1, true, Some(0)), (2, true, Some(0))],
        ),
    ] {
        assert_eq!(found(&mut types, ty, arms), expected, "{arms}");
    }
    let is_impossible =
        |types: &mut Types, ty, arms| types.check(ty, arms).unreachable[0].impossible;
    assert!(is_impossible(&mut types, RESULT, "ok(n)\n failed(_)"));
    assert!(!is_impossible(&mut types, BOOL, "true\n false\n _"));
    // The alternative is what is marked, not the arm.
    let arms = types.arms(INT, "1\n 2 | 1\n _");
    let coverage = check(&mut types, INT, &arms);
    let PatKind::Or(alternatives) = &arms[1].pattern.kind else {
        panic!("not alternatives");
    };
    assert_eq!(coverage.unreachable[0].span, alternatives[1].span);
}

#[test]
fn irrefutable_patterns() {
    let mut types = types();
    for (ty, pattern, expected) in [
        (INT, "n", true),
        (INT, "1", false),
        (OPTIONAL_PAIR, "(a, b)", true),
        (OPTIONAL_PAIR, "(a, true)", false),
        (LOAD_OPTIONAL, "load", false),
        (LOAD, "ready(_)", false),
        (ENDLESS, "more(_)", true),
        (RESULT, "ok(_)", true),
        (BOOL, "true | false", true),
    ] {
        let pattern_of = types.arms(ty, pattern).remove(0).pattern;
        assert_eq!(
            is_irrefutable(&mut types, ty, &pattern_of),
            expected,
            "{pattern}"
        );
    }
}
