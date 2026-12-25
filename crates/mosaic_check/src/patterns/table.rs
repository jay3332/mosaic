//! Usefulness of patterns, after Luc Maranget, *Warnings for pattern matching* (2007).
//!
//! Patterns stand in rows, with a column for each part of the value that is still looked at. A question about rows is
//! split by what the first column can be, and the columns of the payload take its place. Rows, lists of types and what
//! is missing are each stored once, so equal questions are recognized and answered once.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;

use mosaic_base::{Span, Symbol};

use super::pieces::{CHARS, FLOATS, Piece, Writing, cut, place_of_char, place_of_float};
use super::write::Writer;
use super::{Arm, Coverage, Missing, Pat, PatKind, Shape, Shapes, Unreachable};

/// How many rows are looked at to find what is missing.
const STEPS: usize = 1_000_000;
/// The same for a question about one arm, and for all of them together.
const ARM_STEPS: usize = 100_000;
const ALL_ARMS_STEPS: usize = 4_000_000;

/// The number of a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct Type(u32);

/// The number of a pattern; `ANY` matches everything.
type Pattern = u32;
const ANY: Pattern = 0;

/// The number of a list: 0 is empty, others have a first element and the number of the rest.
pub(super) type List = u32;
pub(super) const EMPTY: List = 0;

/// What a value can be made of.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum Domain {
    /// One of these, each with the types of its parts.
    Cases(Vec<Vec<Type>>),
    /// A place in a line.
    Line(Piece, Writing),
    /// One of the literals in the program, or something else, such as one of these.
    Open(&'static [&'static str]),
    /// Can't be told apart.
    Opaque,
}

/// What the first column can be.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub(super) enum Head {
    /// A case by its position. `none` and `false` come before `some` and `true`; a tuple is the only one.
    Case(u32),
    Piece(Piece),
    Literal(Symbol),
    /// No literal of the program.
    Other,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Node {
    Any,
    Make(Head, Vec<Pattern>),
    Or(Vec<Pattern>),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Row {
    first: Pattern,
    rest: List,
}

/// The number of a set of rows of values that aren't matched.
pub(super) type Gap = u32;
/// No values.
pub(super) const COVERED: Gap = 0;
/// All values of no columns.
pub(super) const DONE: Gap = 1;

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum GapNode {
    Covered,
    Done,
    /// Whatever the first column is, this for the others.
    Any(Gap),
    /// For some of what the first column can be, this for its parts and the others.
    Split(Vec<(Head, Gap)>),
}

/// The work was more than is done.
struct TooMuch;

/// Lists that are stored once.
struct Lists<T> {
    items: Vec<T>,
    ids: HashMap<T, u32>,
}

impl<T: Clone + Eq + Hash> Lists<T> {
    fn new(first: impl IntoIterator<Item = T>) -> Self {
        let mut lists = Self {
            items: Vec::new(),
            ids: HashMap::new(),
        };
        for item in first {
            lists.add(item);
        }
        lists
    }

    fn add(&mut self, item: T) -> u32 {
        if let Some(id) = self.ids.get(&item) {
            return *id;
        }
        let id = self.items.len() as u32;
        self.items.push(item.clone());
        self.ids.insert(item, id);
        id
    }
}

pub(super) struct Table<'a, T> {
    shapes: &'a mut dyn Shapes<T>,
    /// Types with their numbers.
    types: Lists<T>,
    shape_of: Vec<Option<Arc<Shape<T>>>>,
    domain_of: Vec<Option<Arc<Domain>>>,
    has_values: HashMap<Type, bool>,
    patterns: Lists<Node>,
    /// Rows of patterns: the first one and the rest. The entry for [`EMPTY`] isn't used.
    rows: Lists<Option<Row>>,
    /// Rows that match everything.
    all_any: Vec<bool>,
    /// Lists of the types of columns.
    columns: Lists<Option<(Type, List)>>,
    gaps: Lists<GapNode>,
    missing: HashMap<(List, Vec<List>), Gap>,
    useful: HashMap<(List, Vec<List>, List), bool>,
    /// Rows that can still be looked at for this question.
    left: usize,
    /// And for all questions about arms.
    left_for_arms: usize,
}

pub(super) fn check<T: Copy + Eq + Hash>(
    shapes: &mut dyn Shapes<T>,
    ty: T,
    arms: &[Arm],
) -> Coverage {
    let mut table = Table::new(shapes);
    let ty = table.type_of(ty);
    let columns = table.only_column(ty);
    let patterns: Vec<Pattern> = arms
        .iter()
        .map(|arm| table.read(ty, &arm.pattern))
        .collect();
    let rows: Vec<List> = patterns
        .iter()
        .map(|pattern| table.row(*pattern, EMPTY))
        .collect();

    let mut coverage = Coverage::default();
    let mut before: Vec<List> = Vec::new();
    for (at, arm) in arms.iter().enumerate() {
        match table.ask(columns, &before, rows[at]) {
            Ok(false) => {
                let impossible = matches!(table.ask(columns, &[], rows[at]), Ok(false));
                let covered_by = match impossible {
                    true => None,
                    false => table.covering(columns, arms, &rows[..at], rows[at]),
                };
                coverage.unreachable.push(Unreachable {
                    arm: at,
                    span: arm.pattern.span,
                    whole: true,
                    covered_by,
                    impossible,
                });
            }
            // An arm that can't be decided isn't blamed.
            Ok(true) | Err(TooMuch) => {
                for (span, alternative) in table.dead_alternatives(ty, columns, &before, arm) {
                    let impossible = matches!(table.ask(columns, &[], alternative), Ok(false));
                    let covered_by = match impossible {
                        true => None,
                        false => table.covering(columns, arms, &rows[..at], alternative),
                    };
                    coverage.unreachable.push(Unreachable {
                        arm: at,
                        span,
                        whole: false,
                        covered_by,
                        impossible,
                    });
                }
            }
        }
        if !arm.guarded && !before.contains(&rows[at]) {
            before.push(rows[at]);
        }
    }

    table.left = STEPS;
    match table.missing(columns, before) {
        Ok(gap) => {
            let (missing, more) = Writer::new(&mut table).write(ty, gap);
            (coverage.missing, coverage.more) = (missing, more);
        }
        Err(TooMuch) => coverage.missing.push(Missing {
            pattern: "_".into(),
            example: "_".into(),
        }),
    }
    coverage
}

impl<'a, T: Copy + Eq + Hash> Table<'a, T> {
    fn new(shapes: &'a mut dyn Shapes<T>) -> Self {
        Self {
            shapes,
            types: Lists::new([]),
            shape_of: Vec::new(),
            domain_of: Vec::new(),
            has_values: HashMap::new(),
            patterns: Lists::new([Node::Any]),
            rows: Lists::new([None]),
            all_any: vec![true],
            columns: Lists::new([None]),
            gaps: Lists::new([GapNode::Covered, GapNode::Done]),
            missing: HashMap::new(),
            useful: HashMap::new(),
            left: 0,
            left_for_arms: ALL_ARMS_STEPS,
        }
    }

    fn type_of(&mut self, ty: T) -> Type {
        let id = self.types.add(ty);
        self.shape_of.resize(self.types.items.len(), None);
        self.domain_of.resize(self.types.items.len(), None);
        Type(id)
    }

    pub(super) fn shape(&mut self, ty: Type) -> Arc<Shape<T>> {
        let at = ty.0 as usize;
        if let Some(shape) = &self.shape_of[at] {
            return shape.clone();
        }
        let shape = Arc::new(self.shapes.shape(self.types.items[at]));
        self.shape_of[at] = Some(shape.clone());
        shape
    }

    pub(super) fn domain(&mut self, ty: Type) -> Arc<Domain> {
        if let Some(domain) = &self.domain_of[ty.0 as usize] {
            return domain.clone();
        }
        let domain = match &*self.shape(ty) {
            Shape::Enum(cases) => Domain::Cases(
                cases
                    .iter()
                    .map(|case| {
                        case.payload
                            .iter()
                            .map(|(_, ty)| self.type_of(*ty))
                            .collect()
                    })
                    .collect(),
            ),
            Shape::Optional(of) => Domain::Cases(vec![vec![], vec![self.type_of(*of)]]),
            Shape::Bool => Domain::Cases(vec![vec![], vec![]]),
            Shape::Tuple(parts) => {
                Domain::Cases(vec![parts.iter().map(|part| self.type_of(*part)).collect()])
            }
            Shape::Int(low, high) => Domain::Line(Piece::new(*low, *high), Writing::Whole),
            Shape::Char => Domain::Line(CHARS, Writing::Char),
            Shape::Float(unit) => Domain::Line(FLOATS, Writing::Float(unit)),
            Shape::Bytes => {
                Domain::Line(Piece::new(i64::MIN.into(), i64::MAX.into()), Writing::Bytes)
            }
            Shape::Text => Domain::Open(&["\"other\"", "\"something else\""]),
            Shape::Color => Domain::Open(&["#000000", "#ffffff", "#808080"]),
            Shape::Opaque => Domain::Opaque,
        };
        let domain = Arc::new(domain);
        self.domain_of[ty.0 as usize] = Some(domain.clone());
        domain
    }

    /// Whether a type has values. A type that contains itself endlessly may count as one that has.
    pub(super) fn has_values(&mut self, ty: Type, depth: u32) -> bool {
        if let Some(known) = self.has_values.get(&ty) {
            return *known;
        }
        let Domain::Cases(cases) = &*self.domain(ty) else {
            return true;
        };
        if depth == 0 || cases.iter().any(Vec::is_empty) {
            return true;
        }
        self.has_values.insert(ty, true);
        let known = cases
            .iter()
            .any(|parts| parts.iter().all(|part| self.has_values(*part, depth - 1)));
        self.has_values.insert(ty, known);
        known
    }

    // Reading patterns.

    fn read(&mut self, ty: Type, pattern: &Pat) -> Pattern {
        let node = match &pattern.kind {
            PatKind::Any => return ANY,
            PatKind::Case(case, parts) => self.make(ty, *case, parts.as_deref()),
            PatKind::None => self.make(ty, 0, None),
            PatKind::Some(part) => self.make(ty, 1, Some(std::slice::from_ref(&**part))),
            PatKind::Bool(value) => self.make(ty, u32::from(*value), None),
            PatKind::Tuple(parts) => self.make(ty, 0, Some(parts)),
            PatKind::Whole(value) => self.whole_range(ty, *value, *value),
            PatKind::WholeRange(low, high) => self.whole_range(ty, *low, *high),
            PatKind::Float(value) if value.is_nan() => Node::Or(vec![]),
            PatKind::Float(value) => {
                let place = place_of_float(*value);
                Node::Make(Head::Piece(Piece::new(place, place)), vec![])
            }
            PatKind::FloatRange {
                start,
                end,
                exclusive,
            } => {
                let end = place_of_float(*end) - i128::from(*exclusive);
                Node::Make(Head::Piece(Piece::new(place_of_float(*start), end)), vec![])
            }
            PatKind::Literal(text) => Node::Make(Head::Literal(*text), vec![]),
            PatKind::Or(alternatives) => {
                let mut all: Vec<Pattern> = Vec::with_capacity(alternatives.len());
                for alternative in alternatives {
                    all.push(self.read(ty, alternative));
                }
                if all.contains(&ANY) {
                    return ANY;
                }
                all.sort_unstable();
                all.dedup();
                if let [only] = all[..] {
                    return only;
                }
                Node::Or(all)
            }
        };
        self.intern(ty, node)
    }

    fn intern(&mut self, ty: Type, node: Node) -> Pattern {
        // `(_, _)` is `_`.
        if let Node::Make(head, parts) = &node
            && parts.iter().all(|part| *part == ANY)
            && self.is_everything(ty, *head)
        {
            return ANY;
        }
        if matches!(node, Node::Make(Head::Piece(piece), _) if piece.is_empty()) {
            return self.patterns.add(Node::Or(vec![]));
        }
        self.patterns.add(node)
    }

    fn make(&mut self, ty: Type, case: u32, parts: Option<&[Pat]>) -> Node {
        let types = match &*self.domain(ty) {
            Domain::Cases(cases) => cases.get(case as usize).cloned().unwrap_or_default(),
            _ => Vec::new(),
        };
        // Without parentheses, or with too few parts after a mistake, the rest is anything.
        let parts = parts.unwrap_or_default();
        let parts = types
            .iter()
            .enumerate()
            .map(|(at, ty)| parts.get(at).map_or(ANY, |part| self.read(*ty, part)))
            .collect();
        Node::Make(Head::Case(case), parts)
    }

    fn whole_range(&mut self, ty: Type, low: i128, high: i128) -> Node {
        let (low, high) = match &*self.domain(ty) {
            Domain::Line(_, Writing::Char) => (place_of_char(low), place_of_char(high)),
            _ => (low, high),
        };
        Node::Make(Head::Piece(Piece::new(low, high)), vec![])
    }

    fn is_everything(&mut self, ty: Type, head: Head) -> bool {
        match (&*self.domain(ty), head) {
            (Domain::Cases(cases), Head::Case(_)) => cases.len() == 1,
            (Domain::Line(whole, _), Head::Piece(piece)) => whole.and(piece) == *whole,
            _ => false,
        }
    }

    fn row(&mut self, first: Pattern, rest: List) -> List {
        let id = self.rows.add(Some(Row { first, rest }));
        if id as usize == self.all_any.len() {
            self.all_any
                .push(first == ANY && self.all_any[rest as usize]);
        }
        id
    }

    /// The first pattern of a row, and the row of the others.
    fn split_row(&self, row: List) -> Row {
        self.rows.items[row as usize].unwrap_or(Row {
            first: ANY,
            rest: EMPTY,
        })
    }

    // Splitting by the first column.

    /// The alternatives of a pattern that aren't `|` themselves, or nothing for one that matches everything.
    fn heads(&self, pattern: Pattern, found: &mut Vec<Pattern>) {
        let mut open = vec![pattern];
        while let Some(pattern) = open.pop() {
            match &self.patterns.items[pattern as usize] {
                Node::Or(alternatives) => open.extend(alternatives.iter().rev()),
                _ => found.push(pattern),
            }
        }
    }

    /// The columns after the first one was found to be `head`.
    pub(super) fn columns_of(&mut self, ty: Type, head: Head, rest: List) -> List {
        let mut columns = rest;
        if let (Domain::Cases(cases), Head::Case(case)) = (&*self.domain(ty), head) {
            for part in cases[case as usize].iter().rev() {
                columns = self.columns.add(Some((*part, columns)));
            }
        }
        columns
    }

    pub(super) fn arity(&mut self, ty: Type, head: Head) -> usize {
        match (&*self.domain(ty), head) {
            (Domain::Cases(cases), Head::Case(case)) => cases[case as usize].len(),
            _ => 0,
        }
    }

    /// A row in which the parts of the first pattern stand instead of it. `None` in place of the pattern: anything.
    fn unpack(&mut self, pattern: Pattern, arity: usize, rest: List) -> List {
        let parts = match &self.patterns.items[pattern as usize] {
            Node::Make(_, parts) => parts.clone(),
            _ => vec![ANY; arity],
        };
        parts
            .iter()
            .rev()
            .fold(rest, |rest, part| self.row(*part, rest))
    }

    /// The rows for each thing that the first column can be, in the order of the declaration. Without `all`, values
    /// that no pattern in the column mentions are left out if some pattern mentions others.
    fn split(
        &mut self,
        ty: Type,
        rows: &[List],
        within: Option<Pattern>,
    ) -> Result<Vec<(Head, Vec<List>)>, TooMuch> {
        self.step(rows.len())?;
        // The patterns of the column, one entry for each alternative, and the rows that match everything here.
        let mut found: Vec<(Pattern, List)> = Vec::new();
        let mut general: Vec<List> = Vec::new();
        let mut heads = Vec::new();
        for row in rows {
            let Row { first, rest } = self.split_row(*row);
            if first == ANY {
                general.push(*row);
                continue;
            }
            heads.clear();
            self.heads(first, &mut heads);
            found.extend(heads.iter().map(|head| (*head, rest)));
        }
        self.step(found.len())?;
        let wanted = within.and_then(|pattern| match &self.patterns.items[pattern as usize] {
            Node::Make(head, _) => Some(*head),
            _ => None,
        });

        let head_of = |table: &Self, pattern: Pattern| match &table.patterns.items[pattern as usize]
        {
            Node::Make(head, _) => *head,
            _ => Head::Other,
        };
        // Which of `found` belong to each head.
        let mut groups: Vec<(Head, Vec<usize>)> = match &*self.domain(ty) {
            Domain::Cases(cases) => {
                let mut groups: Vec<(Head, Vec<usize>)> = (0..cases.len() as u32)
                    .map(|case| (Head::Case(case), Vec::new()))
                    .collect();
                for (at, (pattern, _)) in found.iter().enumerate() {
                    if let Head::Case(case) = head_of(self, *pattern)
                        && let Some((_, group)) = groups.get_mut(case as usize)
                    {
                        group.push(at);
                    }
                }
                groups
            }
            Domain::Line(whole, _) => {
                let mut ranges = Vec::with_capacity(found.len());
                for (at, (pattern, _)) in found.iter().enumerate() {
                    if let Head::Piece(piece) = head_of(self, *pattern) {
                        ranges.push((piece, at));
                    }
                }
                let whole = match wanted {
                    Some(Head::Piece(piece)) => whole.and(piece),
                    _ => *whole,
                };
                cut(whole, &ranges)
                    .into_iter()
                    .map(|(piece, inside)| (Head::Piece(piece), inside))
                    .collect()
            }
            Domain::Open(_) => {
                let mut places: HashMap<Symbol, usize> = HashMap::new();
                let mut groups: Vec<(Head, Vec<usize>)> = Vec::new();
                for (at, (pattern, _)) in found.iter().enumerate() {
                    if let Head::Literal(text) = head_of(self, *pattern) {
                        let place = *places.entry(text).or_insert_with(|| {
                            groups.push((Head::Literal(text), Vec::new()));
                            groups.len() - 1
                        });
                        groups[place].1.push(at);
                    }
                }
                if let Some(Head::Literal(text)) = wanted
                    && !places.contains_key(&text)
                {
                    groups.push((Head::Literal(text), Vec::new()));
                }
                groups.push((Head::Other, Vec::new()));
                groups
            }
            Domain::Opaque => vec![(Head::Other, Vec::new())],
        };
        if let Some(wanted @ (Head::Case(_) | Head::Literal(_))) = wanted {
            groups.retain(|(head, _)| *head == wanted);
        }

        let mut result = Vec::with_capacity(groups.len());
        for (head, members) in groups {
            let arity = self.arity(ty, head);
            self.step(general.len() + members.len())?;
            let mut rows = Vec::with_capacity(general.len() + members.len());
            for at in members {
                let (pattern, rest) = found[at];
                rows.push(self.unpack(pattern, arity, rest));
            }
            for row in &general {
                let rest = self.split_row(*row).rest;
                rows.push(self.unpack(ANY, arity, rest));
            }
            result.push((head, self.tidy(rows)));
        }
        Ok(result)
    }

    /// Without rows that change nothing, and in a fixed order, so that equal questions look the same.
    fn tidy(&self, rows: Vec<List>) -> Vec<List> {
        if let Some(all) = rows.iter().find(|row| self.all_any[**row as usize]) {
            return vec![*all];
        }
        let mut rows = rows;
        rows.sort_unstable();
        rows.dedup();
        rows
    }

    // Questions.

    /// Counts work by the number of rows.
    fn step(&mut self, rows: usize) -> Result<(), TooMuch> {
        self.left = self.left.checked_sub(rows + 1).ok_or(TooMuch)?;
        Ok(())
    }

    /// Whether `asked` matches something that no other row matches, within limits.
    fn ask(&mut self, columns: List, rows: &[List], asked: List) -> Result<bool, TooMuch> {
        let limit = self.left_for_arms.min(ARM_STEPS);
        self.left = limit;
        // Answers are about these rows, and other arms have others.
        self.useful.clear();
        let answer = self.is_useful(columns, rows, asked);
        self.left_for_arms -= limit - self.left;
        answer
    }

    /// The values that no row matches.
    fn missing(&mut self, columns: List, rows: Vec<List>) -> Result<Gap, TooMuch> {
        if rows.iter().any(|row| self.all_any[*row as usize]) {
            return Ok(COVERED);
        }
        let Some((ty, rest)) = self.columns.items[columns as usize] else {
            return Ok(if rows.is_empty() { DONE } else { COVERED });
        };
        let key = (columns, rows);
        if let Some(known) = self.missing.get(&key) {
            return Ok(*known);
        }
        let rows = &key.1;
        let gap = if !self.has_values(ty, 16) {
            COVERED
        } else if rows.iter().all(|row| self.split_row(*row).first == ANY) {
            // Nobody looks at this column.
            self.step(rows.len())?;
            let others = rows.iter().map(|row| self.split_row(*row).rest).collect();
            let others = self.tidy(others);
            match self.missing(rest, others)? {
                COVERED => COVERED,
                gap => self.gaps.add(GapNode::Any(gap)),
            }
        } else {
            let mut parts: Vec<(Head, Gap)> = Vec::new();
            for (head, rows) in self.split(ty, rows, None)? {
                let columns = self.columns_of(ty, head, rest);
                let gap = self.missing(columns, rows)?;
                parts.push((head, gap));
            }
            self.join(ty, parts)
        };
        self.missing.insert(key, gap);
        Ok(gap)
    }

    /// One gap from those for each thing that the first column can be.
    fn join(&mut self, ty: Type, parts: Vec<(Head, Gap)>) -> Gap {
        // If it makes no difference, the column isn't looked at.
        let mut common = None;
        for (head, gap) in &parts {
            let arity = self.arity(ty, *head);
            let rest = self.after_any(*gap, arity);
            if rest.is_none() || common.is_some_and(|common| common != rest) {
                common = None;
                break;
            }
            common = Some(rest);
        }
        match common.flatten() {
            Some(COVERED) => COVERED,
            Some(rest) => self.gaps.add(GapNode::Any(rest)),
            None => {
                let parts: Vec<_> = parts
                    .into_iter()
                    .filter(|(_, gap)| *gap != COVERED)
                    .collect();
                if parts.is_empty() {
                    COVERED
                } else {
                    self.gaps.add(GapNode::Split(parts))
                }
            }
        }
    }

    pub(super) fn gap(&self, gap: Gap) -> &GapNode {
        &self.gaps.items[gap as usize]
    }

    /// Whether a literal occurs in some pattern.
    pub(super) fn has_literal(&self, text: &str) -> bool {
        let node = Node::Make(Head::Literal(text.into()), Vec::new());
        self.patterns.ids.contains_key(&node)
    }

    /// The type of the first column, and the others.
    pub(super) fn split_columns(&self, columns: List) -> Option<(Type, List)> {
        self.columns.items[columns as usize]
    }

    /// Just one column.
    pub(super) fn only_column(&mut self, ty: Type) -> List {
        self.columns.add(Some((ty, EMPTY)))
    }

    /// What is missing after some columns, if these can be anything.
    pub(super) fn after_any(&self, gap: Gap, columns: usize) -> Option<Gap> {
        let mut gap = gap;
        for _ in 0..columns {
            match self.gaps.items[gap as usize] {
                GapNode::Any(rest) => gap = rest,
                GapNode::Covered => return Some(COVERED),
                _ => return None,
            }
        }
        Some(gap)
    }

    /// Whether `asked` matches something that no other row matches.
    fn is_useful(&mut self, columns: List, rows: &[List], asked: List) -> Result<bool, TooMuch> {
        if rows.iter().any(|row| self.all_any[*row as usize]) || rows.contains(&asked) {
            return Ok(false);
        }
        let Some((ty, rest)) = self.columns.items[columns as usize] else {
            return Ok(rows.is_empty());
        };
        if !self.has_values(ty, 16) {
            return Ok(false);
        }
        let Row {
            first,
            rest: asked_rest,
        } = self.split_row(asked);
        let mut alternatives = Vec::new();
        self.heads(first, &mut alternatives);
        if alternatives != [first] {
            for alternative in alternatives {
                let asked = self.row(alternative, asked_rest);
                if self.is_useful(columns, rows, asked)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }

        // Most rows of a large match have nothing in common with the one that is asked about.
        let rows: Vec<List> = rows
            .iter()
            .copied()
            .filter(|row| self.can_meet(*row, asked))
            .collect();
        let key = (columns, rows, asked);
        let rows = &key.1;
        if let Some(known) = self.useful.get(&key) {
            return Ok(*known);
        }
        let mut useful = false;
        if first == ANY && rows.iter().all(|row| self.split_row(*row).first == ANY) {
            self.step(rows.len())?;
            let others = rows.iter().map(|row| self.split_row(*row).rest).collect();
            let others = self.tidy(others);
            useful = self.is_useful(rest, &others, asked_rest)?;
        } else {
            for (head, rows) in self.split(ty, rows, Some(first))? {
                let arity = self.arity(ty, head);
                let columns = self.columns_of(ty, head, rest);
                let asked = self.unpack(first, arity, asked_rest);
                if self.is_useful(columns, &rows, asked)? {
                    useful = true;
                    break;
                }
            }
        }
        self.useful.insert(key, useful);
        Ok(useful)
    }

    /// Whether two rows could match the same value, judging only by the outermost patterns.
    fn can_meet(&self, a: List, b: List) -> bool {
        let (mut a, mut b) = (a, b);
        while a != b && a != EMPTY && b != EMPTY {
            let (left, right) = (self.split_row(a), self.split_row(b));
            let nodes = &self.patterns.items;
            let is_apart = match (&nodes[left.first as usize], &nodes[right.first as usize]) {
                (Node::Make(Head::Piece(a), _), Node::Make(Head::Piece(b), _)) => {
                    a.and(*b).is_empty()
                }
                (Node::Make(a, _), Node::Make(b, _)) => a != b,
                _ => false,
            };
            if is_apart {
                return false;
            }
            (a, b) = (left.rest, right.rest);
        }
        true
    }

    /// The first of some arms that alone matches everything that a row matches.
    fn covering(
        &mut self,
        columns: List,
        arms: &[Arm],
        rows: &[List],
        asked: List,
    ) -> Option<usize> {
        let mut seen = HashSet::new();
        rows.iter().zip(arms).position(|(row, arm)| {
            !arm.guarded
                && seen.insert(*row)
                && matches!(self.ask(columns, &[*row], asked), Ok(false))
        })
    }

    /// The alternatives in a pattern that only match what is matched before, by other arms or by alternatives before
    /// them, each with its span and the row in which it stands alone.
    fn dead_alternatives(
        &mut self,
        ty: Type,
        columns: List,
        before: &[List],
        arm: &Arm,
    ) -> Vec<(Span, List)> {
        let mut search = Search {
            columns,
            guarded: arm.guarded,
            around: Vec::new(),
            dead: Vec::new(),
        };
        self.search(ty, &arm.pattern, before, &mut search);
        search.dead
    }

    fn search(&mut self, ty: Type, pattern: &Pat, before: &[List], search: &mut Search) {
        let (head, parts) = match &pattern.kind {
            PatKind::Or(alternatives) => {
                let mut before = before.to_vec();
                for alternative in alternatives {
                    let alone = self.read(ty, alternative);
                    let row = self.within(alone, &search.around);
                    if matches!(self.ask(search.columns, &before, row), Ok(false)) {
                        search.dead.push((alternative.span, row));
                    } else {
                        self.search(ty, alternative, &before, search);
                    }
                    // With a guard, the same value can come to the next alternative.
                    if !search.guarded {
                        before.push(row);
                    }
                }
                return;
            }
            PatKind::Case(case, Some(parts)) => (*case, &parts[..]),
            PatKind::Tuple(parts) => (0, &parts[..]),
            PatKind::Some(part) => (1, std::slice::from_ref(&**part)),
            _ => return,
        };
        let types = match &*self.domain(ty) {
            Domain::Cases(cases) => cases.get(head as usize).cloned().unwrap_or_default(),
            _ => return,
        };
        let Node::Make(head, read) = self.make(ty, head, Some(parts)) else {
            return;
        };
        for (at, (part, part_type)) in parts.iter().zip(types).enumerate() {
            search.around.push((ty, head, read.clone(), at));
            self.search(part_type, part, before, search);
            search.around.pop();
        }
    }

    /// A row of one pattern: `inner` in the place of one part of each of the patterns around it.
    fn within(&mut self, inner: Pattern, around: &[Around]) -> List {
        let mut pattern = inner;
        for (ty, head, parts, at) in around.iter().rev() {
            let mut parts = parts.clone();
            parts[*at] = pattern;
            pattern = self.intern(*ty, Node::Make(*head, parts));
        }
        self.row(pattern, EMPTY)
    }
}

/// A pattern around another one: its type, its head and parts, and which of the parts it is.
type Around = (Type, Head, Vec<Pattern>, usize);

/// Looking for alternatives that are never reached in one arm.
struct Search {
    columns: List,
    guarded: bool,
    around: Vec<Around>,
    dead: Vec<(Span, List)>,
}
