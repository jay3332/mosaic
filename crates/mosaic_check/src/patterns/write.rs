//! What is missing, written in Mosaic.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use super::pieces::{FLOATS, Piece, Writing, char_at, float_at, place_of_float};
use super::table::{COVERED, Domain, EMPTY, Gap, GapNode, Head, List, Table, Type};
use super::{Missing, Shape};

/// More missing patterns than this are cut off.
const MOST: usize = 50;
/// More alternatives than this inside a pattern become `_`.
const ALTERNATIVES: usize = 4;
/// Types with more values than this get no patterns such as `101..2147483647`, but `_`.
const NARROW: i128 = 256;

/// The text for one column.
#[derive(Clone, Debug)]
struct Cell {
    pattern: Arc<str>,
    example: Arc<str>,
}

impl Cell {
    fn new(pattern: &str, example: &str) -> Self {
        Self {
            pattern: pattern.into(),
            example: example.into(),
        }
    }

    fn same(text: &str) -> Self {
        Self::new(text, text)
    }

    fn any() -> Self {
        Self::same("_")
    }

    fn is_any(&self) -> bool {
        &*self.pattern == "_"
    }
}

/// Texts for some columns, the last column first.
type Line = Vec<Cell>;

/// Where a column stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    /// It is the whole value.
    Top,
    /// It is the value in an optional that is the whole value.
    Present,
    Inside,
}

pub(super) struct Writer<'t, 'a, T> {
    table: &'t mut Table<'a, T>,
    done: HashMap<(List, Gap), Arc<[Line]>>,
    more: bool,
}

impl<'t, 'a, T: Copy + Eq + Hash> Writer<'t, 'a, T> {
    pub fn new(table: &'t mut Table<'a, T>) -> Self {
        Self {
            table,
            done: HashMap::new(),
            more: false,
        }
    }

    /// The missing values of a type, and whether there are more.
    pub fn write(mut self, ty: Type, gap: Gap) -> (Vec<Missing>, bool) {
        let columns = self.table.only_column(ty);
        let lines = self.lines(columns, gap, At::Top);
        let mut seen = HashSet::new();
        let mut missing = Vec::new();
        for cell in lines.iter().flatten() {
            if seen.insert(cell.pattern.clone()) {
                missing.push(Missing {
                    pattern: cell.pattern.to_string(),
                    example: cell.example.to_string(),
                });
            }
        }
        (missing, self.more)
    }

    fn lines(&mut self, columns: List, gap: Gap, at: At) -> Arc<[Line]> {
        if gap == COVERED {
            return Arc::new([]);
        }
        let Some((ty, rest)) = self.table.split_columns(columns) else {
            return Arc::new([Vec::new()]);
        };
        let key = (columns, gap);
        if at == At::Inside
            && let Some(known) = self.done.get(&key)
        {
            return known.clone();
        }
        let mut lines = match self.table.gap(gap).clone() {
            GapNode::Covered | GapNode::Done => Vec::new(),
            GapNode::Any(rest_gap) => {
                let cells = self.anything(ty, at);
                self.with(&cells, rest, rest_gap)
            }
            GapNode::Split(parts) => match &*self.table.domain(ty) {
                Domain::Cases(_) => self.cases(ty, &parts, rest, at),
                Domain::Line(whole, writing) => self.pieces(*whole, *writing, &parts, rest, at),
                Domain::Open(examples) => self.literals(examples, &parts, rest),
                Domain::Opaque => self.literals(&[], &parts, rest),
            },
        };
        if lines.len() > MOST {
            lines.truncate(MOST);
            self.more = true;
        }
        let lines: Arc<[Line]> = lines.into();
        if at == At::Inside {
            self.done.insert(key, lines.clone());
        }
        lines
    }

    /// Each cell before each line of the other columns.
    fn with(&mut self, cells: &[Cell], rest: List, gap: Gap) -> Vec<Line> {
        let others = self.lines(rest, gap, At::Inside);
        let mut lines = Vec::with_capacity(cells.len() * others.len());
        for cell in cells {
            for line in others.iter() {
                let mut line = line.clone();
                line.push(cell.clone());
                lines.push(line);
            }
        }
        lines
    }

    /// Everything is missing. If that is the whole value, its cases say more than `_`.
    fn anything(&mut self, ty: Type, at: At) -> Vec<Cell> {
        if at == At::Present {
            return vec![Cell::same("value")];
        }
        let shape = self.table.shape(ty);
        let count = match &*shape {
            Shape::Enum(cases) => cases.len(),
            Shape::Optional(_) | Shape::Bool => 2,
            _ => 0,
        };
        if at == At::Inside || !(2..=MOST).contains(&count) {
            return vec![Cell::any()];
        }
        let mut cells = Vec::new();
        for case in 0..count as u32 {
            let head = Head::Case(case);
            let columns = self.table.columns_of(ty, head, EMPTY);
            if self.all_have_values(columns) {
                cells.push(self.any_of_case(ty, case, at));
            }
        }
        cells
    }

    fn all_have_values(&mut self, columns: List) -> bool {
        let mut columns = columns;
        while let Some((ty, rest)) = self.table.split_columns(columns) {
            if !self.table.has_values(ty, 16) {
                return false;
            }
            columns = rest;
        }
        true
    }

    fn any_of_case(&mut self, ty: Type, case: u32, at: At) -> Cell {
        let arity = self.table.arity(ty, Head::Case(case));
        if at != At::Inside && matches!(&*self.table.shape(ty), Shape::Optional(_)) && case == 1 {
            return Cell::same("value");
        }
        self.case(ty, case, &vec![Cell::any(); arity], at)
    }

    /// A case with its parts.
    fn case(&mut self, ty: Type, case: u32, parts: &[Cell], at: At) -> Cell {
        let list = |text: fn(&Cell) -> &str| {
            let parts: Vec<&str> = parts.iter().map(text).collect();
            parts.join(", ")
        };
        let (pattern, example) = (list(|cell| &*cell.pattern), list(|cell| &*cell.example));
        match &*self.table.shape(ty) {
            Shape::Enum(cases) => {
                let dot = if at == At::Inside { "." } else { "" };
                let name = cases[case as usize].name;
                if parts.is_empty() {
                    return Cell::same(&format!("{dot}{name}"));
                }
                Cell::new(
                    &format!("{dot}{name}({pattern})"),
                    &format!("{dot}{name}({example})"),
                )
            }
            Shape::Bool => Cell::same(if case == 0 { "false" } else { "true" }),
            Shape::Optional(_) if case == 0 => Cell::same("none"),
            Shape::Tuple(_) => {
                if parts.iter().all(Cell::is_any) && example == pattern {
                    return Cell::any();
                }
                Cell::new(&format!("({pattern})"), &format!("({example})"))
            }
            // A present value is written like the value. Next to `none` that isn't possible for another `none`.
            _ if pattern == "none" => Cell::any(),
            _ => Cell::new(&pattern, &example),
        }
    }

    fn cases(&mut self, ty: Type, parts: &[(Head, Gap)], rest: List, at: At) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut merged: HashSet<u32> = HashSet::new();
        let is_optional = matches!(&*self.table.shape(ty), Shape::Optional(_));
        for (index, (head, gap)) in parts.iter().enumerate() {
            let Head::Case(case) = *head else { continue };
            if merged.contains(&case) {
                continue;
            }
            let arity = self.table.arity(ty, *head);
            if let Some(rest_gap) = self.table.after_any(*gap, arity) {
                // Cases in which nothing else is looked at stand together, but as arms each gets its own.
                let mut same = vec![case];
                if at == At::Inside {
                    for (head, gap) in &parts[index + 1..] {
                        let arity = self.table.arity(ty, *head);
                        if let Head::Case(case) = *head
                            && self.table.after_any(*gap, arity) == Some(rest_gap)
                        {
                            same.push(case);
                        }
                    }
                }
                let cells: Vec<Cell> = same
                    .iter()
                    .map(|case| self.any_of_case(ty, *case, at))
                    .collect();
                merged.extend(same);
                lines.extend(self.with(&[one_of(&cells)], rest, rest_gap));
                continue;
            }
            let columns = self.table.columns_of(ty, *head, rest);
            let inside = match at {
                At::Top | At::Present if is_optional => At::Present,
                _ => At::Inside,
            };
            for line in self.lines(columns, *gap, inside).iter() {
                let mut line = line.clone();
                let mut parts = line.split_off(line.len() - arity);
                parts.reverse();
                line.push(self.case(ty, case, &parts, at));
                lines.push(line);
            }
        }
        lines
    }

    fn pieces(
        &mut self,
        whole: Piece,
        writing: Writing,
        parts: &[(Head, Gap)],
        rest: List,
        at: At,
    ) -> Vec<Line> {
        // Pieces with the same rest.
        let mut groups: Vec<(Gap, Vec<Piece>)> = Vec::new();
        let mut places: HashMap<Gap, usize> = HashMap::new();
        for (head, gap) in parts {
            let Head::Piece(piece) = *head else { continue };
            let place = *places.entry(*gap).or_insert_with(|| {
                groups.push((*gap, Vec::new()));
                groups.len() - 1
            });
            let group = &mut groups[place].1;
            match group.last_mut() {
                Some(last) if last.high + 1 == piece.low => last.high = piece.high,
                _ => group.push(piece),
            }
        }
        let mut lines = Vec::new();
        for (gap, pieces) in groups {
            let is_open = pieces
                .iter()
                .any(|piece| piece.low == whole.low || piece.high == whole.high);
            let cells = if is_open && whole.high - whole.low >= NARROW {
                vec![Cell::new("_", &example(whole, writing, &pieces))]
            } else {
                let cells: Vec<Cell> = pieces
                    .iter()
                    .take(MOST + 1)
                    .map(|piece| {
                        Cell::new(&range(writing, *piece), &example(whole, writing, &[*piece]))
                    })
                    .collect();
                if at == At::Inside {
                    vec![one_of(&cells)]
                } else {
                    cells
                }
            };
            lines.extend(self.with(&cells, rest, gap));
        }
        lines
    }

    fn literals(&mut self, examples: &[&str], parts: &[(Head, Gap)], rest: List) -> Vec<Line> {
        let free = examples.iter().find(|text| !self.table.has_literal(text));
        let other = Cell::new("_", free.unwrap_or(&"_"));
        let mut lines = Vec::new();
        for (head, gap) in parts {
            let cell = match head {
                Head::Literal(text) => Cell::same(text.as_str()),
                _ => other.clone(),
            };
            lines.extend(self.with(&[cell], rest, *gap));
        }
        lines
    }
}

/// `a | b`, or `_` if there are many.
fn one_of(cells: &[Cell]) -> Cell {
    if cells.len() > ALTERNATIVES || cells.iter().any(Cell::is_any) {
        let example = cells.first().map_or("_", |cell| &*cell.example);
        return Cell::new("_", example);
    }
    let all: Vec<&str> = cells.iter().map(|cell| &*cell.pattern).collect();
    Cell::new(&all.join(" | "), &cells[0].example)
}

/// A range as a pattern. It can match a little more than the piece, but nothing that isn't matched before.
fn range(writing: Writing, piece: Piece) -> String {
    let Writing::Float(_) = writing else {
        return if piece.low == piece.high {
            text(writing, piece.low)
        } else {
            format!(
                "{}..{}",
                text(writing, piece.low),
                text(writing, piece.high)
            )
        };
    };
    if piece.low == piece.high {
        return text(writing, piece.low);
    }
    // After `0..1` comes the next float, but `1` is what one would write, and before `2` ends `..<2`.
    let shorter = |a: String, b: String| {
        if b.len() < a.len() {
            (b, true)
        } else {
            (a, false)
        }
    };
    let (start, _) = shorter(text(writing, piece.low), text(writing, piece.low - 1));
    let (end, exclusive) = shorter(text(writing, piece.high), text(writing, piece.high + 1));
    let dots = if exclusive { "..<" } else { ".." };
    format!("{start}{dots}{end}")
}

/// A value in one of some pieces that is likely to say something.
fn example(whole: Piece, writing: Writing, pieces: &[Piece]) -> String {
    let inner = pieces
        .iter()
        .find(|piece| piece.low != whole.low && piece.high != whole.high);
    let last = pieces.iter().rfind(|piece| piece.low != whole.low);
    let (piece, from_below) = match (inner.or(last), pieces.first()) {
        (Some(piece), _) => (*piece, true),
        (None, Some(piece)) => (*piece, piece.high == whole.high),
        (None, None) => return "_".into(),
    };
    if let Writing::Float(_) = writing {
        return text(writing, simple_float(piece, from_below));
    }
    text(writing, if from_below { piece.low } else { piece.high })
}

/// The place of a float with few digits in a piece.
fn simple_float(piece: Piece, from_below: bool) -> i128 {
    // Infinities and NaN only if there is nothing else.
    let finite = piece.and(Piece::new(FLOATS.low + 1, FLOATS.high - 2));
    if finite.is_empty() {
        return piece.low;
    }
    let inside = |value: f64| {
        let place = place_of_float(value);
        (finite.low..=finite.high).contains(&place).then_some(place)
    };
    let (low, high) = (float_at(finite.low), float_at(finite.high));
    let near = if from_below { low.ceil() } else { high.floor() };
    if let Some(place) = inside(near) {
        return place;
    }
    let mut scale = 10.0;
    for _ in 0..17 {
        if let Some(place) = inside((low * scale).ceil() / scale) {
            return place;
        }
        scale *= 10.0;
    }
    finite.low
}

fn text(writing: Writing, place: i128) -> String {
    match writing {
        Writing::Whole => place.to_string(),
        Writing::Char => match char_at(place) {
            '\n' => "'\\n'".into(),
            '\t' => "'\\t'".into(),
            '\r' => "'\\r'".into(),
            c @ ('\\' | '\'') => format!("'\\{c}'"),
            c if c.is_control() || (!c.is_ascii() && !c.is_alphanumeric()) => {
                format!("'\\u{{{:x}}}'", u32::from(c))
            }
            c => format!("'{c}'"),
        },
        Writing::Float(unit) => {
            let value = float_at(place);
            if value.is_nan() {
                return "NaN".into();
            }
            if value.is_infinite() {
                return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
            }
            format!("{}{unit}", number(value))
        }
        Writing::Bytes if place != 0 && place % 1_000_000 == 0 => {
            format!("{}mb", place / 1_000_000)
        }
        Writing::Bytes => format!("{}kb", number(place as f64 / 1000.0)),
    }
}

fn number(value: f64) -> String {
    let text = format!("{value:?}");
    text.strip_suffix(".0").map_or(text.clone(), str::to_owned)
}
