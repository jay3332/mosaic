//! Random patterns against trying every value.

use super::*;

#[derive(Clone, PartialEq, Debug)]
enum Value {
    Case(u32, Vec<Value>),
    None,
    Some(Box<Value>),
    Bool(bool),
    Tuple(Vec<Value>),
    Whole(i128),
    Float(f64),
    Text(&'static str),
}

const TEXTS: [&str; 3] = ["\"a\"", "\"b\"", "\"other\""];
/// The ends of ranges.
const FLOATS: [f64; 6] = [-1.0, 0.0, 0.5, 1.0, 1.5, 2.0];
/// These, and values around them.
const ALL_FLOATS: [f64; 15] = [
    f64::NEG_INFINITY,
    -2.0,
    -1.0,
    -0.5,
    0.0,
    0.25,
    0.5,
    0.75,
    1.0,
    1.25,
    1.5,
    1.75,
    2.0,
    f64::INFINITY,
    f64::NAN,
];

fn product(parts: Vec<Vec<Value>>) -> Vec<Vec<Value>> {
    parts.into_iter().fold(vec![vec![]], |all, part| {
        all.iter()
            .flat_map(|start| {
                part.iter()
                    .map(move |value| [&start[..], std::slice::from_ref(value)].concat())
            })
            .collect()
    })
}

impl Types {
    fn values(&self, ty: Ty) -> Vec<Value> {
        let all = |parts: &[Ty]| product(parts.iter().map(|ty| self.values(*ty)).collect());
        match &self.0[ty] {
            Def::Enum(cases) => (0..)
                .zip(cases)
                .flat_map(|(at, (_, payload))| {
                    all(payload)
                        .into_iter()
                        .map(move |parts| Value::Case(at, parts))
                })
                .collect(),
            Def::Optional(of) => std::iter::once(Value::None)
                .chain(
                    self.values(*of)
                        .into_iter()
                        .map(|value| Value::Some(Box::new(value))),
                )
                .collect(),
            Def::Bool => vec![Value::Bool(false), Value::Bool(true)],
            Def::Tuple(parts) => all(parts).into_iter().map(Value::Tuple).collect(),
            Def::Int(low, high) => (*low..=*high).map(Value::Whole).collect(),
            Def::Float(_) => ALL_FLOATS.map(Value::Float).to_vec(),
            Def::Text => TEXTS.map(Value::Text).to_vec(),
            other => panic!("{other:?}"),
        }
    }
}

fn matches(pattern: &Pat, value: &Value) -> bool {
    let all = |patterns: &[Pat], values: &[Value]| {
        patterns
            .iter()
            .zip(values)
            .all(|(pattern, value)| matches(pattern, value))
    };
    match (&pattern.kind, value) {
        (PatKind::Any, _) => true,
        (PatKind::Or(all), _) => all.iter().any(|one| matches(one, value)),
        (PatKind::Case(case, parts), Value::Case(at, values)) => {
            case == at && parts.as_ref().is_none_or(|parts| all(parts, values))
        }
        (PatKind::None, value) => *value == Value::None,
        (PatKind::Some(part), Value::Some(value)) => matches(part, value),
        (PatKind::Some(_), Value::None) => false,
        (PatKind::Bool(a), Value::Bool(b)) => a == b,
        (PatKind::Tuple(parts), Value::Tuple(values)) => all(parts, values),
        (PatKind::Whole(a), Value::Whole(b)) => a == b,
        (PatKind::WholeRange(low, high), Value::Whole(value)) => (low..=high).contains(&value),
        (PatKind::Float(a), Value::Float(b)) => a == b,
        (
            PatKind::FloatRange {
                start,
                end,
                exclusive,
            },
            Value::Float(value),
        ) => {
            value >= start
                && if *exclusive {
                    value < end
                } else {
                    value <= end
                }
        }
        (PatKind::Literal(a), Value::Text(b)) => a.as_str() == *b,
        (pattern, value) => panic!("{pattern:?} for {value:?}"),
    }
}

pub(super) struct Random(pub u64);

impl Random {
    pub(super) fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 33) as usize % limit
    }

    fn pattern(&mut self, types: &Types, ty: Ty, depth: usize, next: &mut u32) -> Pat {
        // Each has its own place, by which it is found again.
        *next += 1;
        let span = Span::new(FileId(0), *next, *next + 1);
        let general = if depth == 0 { 2 } else { 4 };
        if self.below(general) == 0 {
            return Pat::new(span, PatKind::Any);
        }
        if depth > 0 && self.below(4) == 0 {
            let count = 2 + self.below(2);
            let all = (0..count)
                .map(|_| self.pattern(types, ty, depth - 1, next))
                .collect();
            return Pat::new(span, PatKind::Or(all));
        }
        let depth = depth.saturating_sub(1);
        let mut parts = |random: &mut Self, parts: &[Ty]| -> Vec<Pat> {
            parts
                .iter()
                .map(|ty| random.pattern(types, *ty, depth, next))
                .collect()
        };
        let kind = match &types.0[ty] {
            Def::Enum(cases) => {
                let at = self.below(cases.len());
                let written = self.below(4) > 0 && !cases[at].1.is_empty();
                PatKind::Case(at as u32, written.then(|| parts(self, &cases[at].1)))
            }
            Def::Optional(_) if self.below(3) == 0 => PatKind::None,
            Def::Optional(of) => PatKind::Some(Box::new(parts(self, &[*of]).remove(0))),
            Def::Bool => PatKind::Bool(self.below(2) == 0),
            Def::Tuple(of) => PatKind::Tuple(parts(self, of)),
            Def::Int(low, high) => {
                let count = (high - low + 1) as usize;
                let (a, b) = (self.below(count) as i128, self.below(count) as i128);
                if self.below(2) == 0 {
                    PatKind::Whole(low + a)
                } else {
                    PatKind::WholeRange(low + a.min(b), low + a.max(b))
                }
            }
            Def::Float(_) => {
                let (a, b) = (self.below(6), self.below(6));
                if a >= b {
                    PatKind::Float(FLOATS[a])
                } else {
                    PatKind::FloatRange {
                        start: FLOATS[a],
                        end: FLOATS[b],
                        exclusive: self.below(2) == 0,
                    }
                }
            }
            Def::Text => PatKind::Literal(TEXTS[self.below(2)].into()),
            other => panic!("{other:?}"),
        };
        Pat::new(span, kind)
    }
}

/// An alternative, the pattern in which only it is left, and those for the alternatives before it.
type Alternative = (Span, Pat, Vec<Pat>);

fn alternatives(pattern: &Pat) -> Vec<Alternative> {
    let with_child = |at: usize, child: Pat| {
        let mut pattern = pattern.clone();
        match &mut pattern.kind {
            PatKind::Case(_, Some(parts)) | PatKind::Tuple(parts) => parts[at] = child,
            PatKind::Some(part) => **part = child,
            _ => {}
        }
        pattern
    };
    let children = match &pattern.kind {
        PatKind::Or(all) => {
            let mut found = Vec::new();
            for (at, one) in all.iter().enumerate() {
                found.push((one.span, one.clone(), all[..at].to_vec()));
                for (span, inner, earlier) in alternatives(one) {
                    found.push((span, inner, [&all[..at], &earlier].concat()));
                }
            }
            return found;
        }
        PatKind::Case(_, Some(parts)) | PatKind::Tuple(parts) => &parts[..],
        PatKind::Some(part) => std::slice::from_ref(&**part),
        _ => &[],
    };
    let mut found = Vec::new();
    for (at, child) in children.iter().enumerate() {
        for (span, inner, earlier) in alternatives(child) {
            let earlier = earlier.into_iter().map(|one| with_child(at, one)).collect();
            found.push((span, with_child(at, inner), earlier));
        }
    }
    found
}

#[test]
fn answers_are_those_of_trying_everything() {
    let mut types = Types(vec![
        Def::Bool,
        Def::Int(0, 5),
        Def::Int(0, 299),
        Def::Text,
        Def::Float(""),
        Def::Enum(vec![("a", vec![]), ("b", vec![0]), ("c", vec![1, 0])]),
        Def::Optional(5),
        Def::Tuple(vec![0, 5]),
        Def::Tuple(vec![6, 0, 3]),
        Def::Enum(vec![
            ("x", vec![7]),
            ("y", vec![6]),
            ("z", vec![]),
            ("w", vec![4]),
        ]),
        Def::Tuple(vec![0, 0, 0, 0]),
        Def::Optional(9),
        Def::Tuple(vec![4, 0]),
        Def::Tuple(vec![1, 1, 1]),
        Def::Tuple(vec![5, 5]),
    ]);
    let values: Vec<Vec<Value>> = (0..types.0.len()).map(|ty| types.values(ty)).collect();
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let (mut complete, mut dead, mut dead_parts) = (0, 0, 0);
    for round in 0..12_000 {
        let ty = random.below(types.0.len());
        let mut next = 0;
        let arms: Vec<Arm> = (0..random.below(9))
            .map(|_| Arm {
                pattern: random.pattern(&types, ty, 3, &mut next),
                guarded: random.below(5) == 0,
            })
            .collect();
        let coverage = check(&mut types, ty, &arms);
        let values = &values[ty];
        let covers = |arm: &Arm, value: &Value| !arm.guarded && matches(&arm.pattern, value);
        let show = || {
            format!(
                "round {round}, type {ty}: {:?}\n{arms:#?}\n{coverage:#?}",
                types.0[ty]
            )
        };

        // What is missing.
        let open: Vec<&Value> = values
            .iter()
            .filter(|value| !arms.iter().any(|arm| covers(arm, value)))
            .collect();
        assert_eq!(coverage.missing.is_empty(), open.is_empty(), "{}", show());
        complete += usize::from(open.is_empty());
        let written: Vec<Pat> = coverage
            .missing
            .iter()
            .map(|missing| types.arms(ty, &missing.pattern).remove(0).pattern)
            .collect();
        for pattern in &written {
            assert!(
                open.iter().any(|value| matches(pattern, value)),
                "{}",
                show()
            );
        }
        if !coverage.more {
            for value in &open {
                let found = written.iter().any(|pattern| matches(pattern, value));
                assert!(found, "{value:?} isn't mentioned\n{}", show());
            }
        }
        for missing in &coverage.missing {
            // Floats that aren't tried here can be examples, too.
            if ![4, 9, 11, 12].contains(&ty) {
                let example = types.arms(ty, &missing.example).remove(0).pattern;
                let found = open.iter().any(|value| matches(&example, value));
                assert!(found, "{} isn't missing\n{}", missing.example, show());
            }
        }

        // What isn't reached.
        let mut expected = Vec::new();
        for (at, arm) in arms.iter().enumerate() {
            let before = |value: &&Value| !arms[..at].iter().any(|arm| covers(arm, value));
            let left: Vec<&Value> = values.iter().filter(before).collect();
            let covered_by = |pattern: &Pat| {
                if !values.iter().any(|value| matches(pattern, value)) {
                    return None;
                }
                arms[..at].iter().position(|arm| {
                    let mut values = values.iter().filter(|value| matches(pattern, value));
                    !arm.guarded && values.all(|value| matches(&arm.pattern, value))
                })
            };
            if !left.iter().any(|value| matches(&arm.pattern, value)) {
                expected.push((at, arm.pattern.span, true, covered_by(&arm.pattern)));
                dead += 1;
                continue;
            }
            for (span, one, earlier) in alternatives(&arm.pattern) {
                let is_reached = left.iter().any(|value| {
                    let mut earlier = earlier.iter().filter(|_| !arm.guarded);
                    matches(&one, value) && !earlier.any(|pattern| matches(pattern, value))
                });
                if !is_reached {
                    expected.push((at, span, false, covered_by(&one)));
                }
            }
        }
        let found: Vec<_> = coverage
            .unreachable
            .iter()
            .map(|one| (one.arm, one.span, one.whole, one.covered_by))
            .collect();
        for one in &found {
            assert!(expected.contains(one), "{one:?} is wrong\n{}", show());
            dead_parts += usize::from(!one.2);
        }
        // Alternatives inside of a dead one aren't reported again.
        for one in &expected {
            let inside_dead = || {
                coverage.unreachable.iter().any(|dead| {
                    dead.arm == one.0
                        && !dead.whole
                        && contains(&arms[one.0].pattern, dead.span, one.1)
                })
            };
            assert!(
                found.contains(one) || !one.2 && inside_dead(),
                "{one:?} is left out\n{}",
                show()
            );
        }
    }
    assert!(
        complete > 500 && dead > 1000 && dead_parts > 1000,
        "{complete} {dead} {dead_parts}"
    );
}

/// Whether the part of a pattern at `outer` contains the one at `inner`.
fn contains(pattern: &Pat, outer: Span, inner: Span) -> bool {
    fn has(pattern: &Pat, span: Span) -> bool {
        pattern.span == span
            || match &pattern.kind {
                PatKind::Case(_, Some(parts)) | PatKind::Tuple(parts) | PatKind::Or(parts) => {
                    parts.iter().any(|part| has(part, span))
                }
                PatKind::Some(part) => has(part, span),
                _ => false,
            }
    }
    if pattern.span == outer {
        return has(pattern, inner);
    }
    match &pattern.kind {
        PatKind::Case(_, Some(parts)) | PatKind::Tuple(parts) | PatKind::Or(parts) => {
            parts.iter().any(|part| contains(part, outer, inner))
        }
        PatKind::Some(part) => contains(part, outer, inner),
        _ => false,
    }
}
