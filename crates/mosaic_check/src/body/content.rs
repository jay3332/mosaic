//! `asset.value<List<Article>>("articles.json")`: a file with data as a constant.
//!
//! It means what `json.decode` gives for the same data while the program runs, for which `json/read.rs` of the interpreter is the rule. That one
//! stops at the first mistake. Here all of them are reported, at their places in the file, together with what nobody would notice otherwise.

use std::borrow::Cow;

use mosaic_base::{Diagnostic, FileId, FixStatus, SourceMap, Span, Symbol};
use mosaic_ir::const_intrinsics::{
    parse_color, parse_date, parse_float, parse_instant, parse_int, parse_time, parse_whole,
};
use mosaic_ir::json::{JsonCase, JsonForm, JsonForms};
use mosaic_ir::{
    Const, Conversion, Dim, EnumId, Expr, ExprKind, IntTy, RefinedId, StructId, Ty, TyId,
};

use super::Body;
use crate::assets::Written;
use crate::assets::data::{Data, Entry, Format, Kind};
use crate::consts::PendingProof;
use crate::decl::DefaultOf;
use crate::hash::Map;

/// How many mistakes and warnings of one file are reported.
const MOST_PROBLEMS: usize = 20;
/// How deep values can be in each other. Programs with deeper constants would be too much for some compilers.
const DEEPEST: usize = 100;

/// Something was reported, or is counted at least.
struct Wrong;

type Read<T = Expr> = Result<T, Wrong>;

/// What a value is, for messages.
#[derive(Clone, Copy)]
enum Subject<'n> {
    /// All of the file.
    Whole,
    /// The value with this name.
    Named(&'n str),
    /// An item of a list, or of the one with this name.
    Item(Option<&'n str>),
}

impl<'n> Subject<'n> {
    /// What an item in it is.
    fn item(self) -> Self {
        match self {
            Self::Named(name) => Self::Item(Some(name)),
            Self::Whole | Self::Item(_) => Self::Item(None),
        }
    }
}

impl std::fmt::Display for Subject<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Whole => f.write_str("this file"),
            Self::Named(name) => write!(f, "`{name}`"),
            Self::Item(Some(name)) => write!(f, "an item of `{name}`"),
            Self::Item(None) => f.write_str("an item"),
        }
    }
}

fn tell_of_more(last: &mut Diagnostic, more: usize) {
    match more {
        0 => {}
        1 => last.notes.push("there is one more in this file".into()),
        _ => (last.notes).push(format!("there are {more} more in this file")),
    }
}

/// Leaves out values of files that a refinement type refuses, when one call has found too many of them. They are only found when constants are
/// evaluated, which is later than everything else, so they are counted by themselves.
pub(crate) fn limited(refused: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut kept: Vec<Diagnostic> = Vec::with_capacity(refused.len().min(MOST_PROBLEMS));
    // How many a call has found, and the last one that is kept.
    let mut calls: Map<(FileId, Span), (usize, usize)> = Map::default();
    for one in refused {
        let file = one.span.file;
        if SourceMap::is_found(file) {
            let (count, last) = calls.entry((file, one.place_in_code())).or_default();
            *count += 1;
            if *count > MOST_PROBLEMS {
                continue;
            }
            *last = kept.len();
        }
        kept.push(one);
    }
    for (count, last) in calls.into_values() {
        tell_of_more(&mut kept[last], count.saturating_sub(MOST_PROBLEMS));
    }
    kept
}

/// Reads one file.
struct Reader<'b, 'c, 'a, 'f> {
    body: &'b mut Body<'c, 'a>,
    file: Written<'f>,
    format: Format,
    forms: JsonForms,
    /// The call in the program, which is the place of the value.
    call: Span,
    problems: Vec<Diagnostic>,
    /// How many more there are.
    more: usize,
}

impl<'a> Body<'_, 'a> {
    /// The value of type `ty` that a file has. `call` is where the program asks for it.
    ///
    /// Whoever calls this has made sure that the type is known and can be read.
    pub(super) fn read_content(
        &mut self,
        file: Written<'_>,
        format: Format,
        data: &Data<'_>,
        ty: TyId,
        call: Span,
    ) -> Option<Expr> {
        let forms = JsonForms::of(&self.c.program);
        let mut reader = Reader {
            body: self,
            file,
            format,
            forms,
            call,
            problems: Vec::new(),
            more: 0,
        };
        let value = reader.value(data, ty, Subject::Whole, 0);
        let (problems, more) = (reader.problems, reader.more);
        self.report_content(problems, more, ty, call);
        value.ok()
    }

    /// Reports what is wrong in a file, in the order of its lines.
    pub(super) fn report_content(
        &mut self,
        mut problems: Vec<Diagnostic>,
        more: usize,
        ty: TyId,
        call: Span,
    ) {
        problems.sort_by_key(|problem| problem.span.start);
        let more = more + problems.len().saturating_sub(MOST_PROBLEMS);
        problems.truncate(MOST_PROBLEMS);
        if let Some(last) = problems.last_mut() {
            tell_of_more(last, more);
        }
        let read_as = format!("read as a `{}` here", self.show(ty));
        for problem in problems {
            self.report(problem.label(call, read_as.clone()));
        }
    }
}

impl Reader<'_, '_, '_, '_> {
    fn report(&mut self, problem: Diagnostic) {
        // An error is worth more than a warning.
        if self.problems.len() < MOST_PROBLEMS {
            self.problems.push(problem);
            return;
        }
        self.more += 1;
        if problem.is_error()
            && let Some(at) = self.problems.iter().rposition(|p| !p.is_error())
        {
            self.problems.remove(at);
            self.problems.push(problem);
        }
    }

    #[cold]
    fn wrong<T>(&mut self, span: Span, message: impl Into<String>) -> Read<T> {
        self.report(Diagnostic::error("asset.content", span, message));
        Err(Wrong)
    }

    #[cold]
    fn expected<T>(&mut self, wanted: &str, data: &Data<'_>, subject: Subject<'_>) -> Read<T> {
        let found = match (&data.kind, self.format) {
            (Kind::Object(_), Format::Toml) => "a table",
            (Kind::Object(_), Format::Head) => "a group of names",
            (Kind::Null, Format::Head) => {
                let message = format!("{subject} has to be {wanted}, and nothing stands here");
                return self.wrong(data.span, message);
            }
            (kind, _) => kind.name(),
        };
        let wanted = match (wanted, self.format) {
            ("an object", Format::Toml) => "a table",
            ("an object", Format::Head) => "a group of names",
            ("a text or an object", Format::Toml) => "a text or a table",
            ("a text or an object", Format::Head) => "a text or a group of names",
            _ => wanted,
        };
        self.wrong(
            data.span,
            format!("{subject} has to be {wanted}, and this is {found}"),
        )
    }

    fn make(&self, kind: ExprKind, ty: TyId) -> Expr {
        Expr::new(kind, ty, self.call)
    }

    fn constant(&self, value: Const, ty: TyId) -> Expr {
        self.make(ExprKind::Const(value), ty)
    }

    fn kind(&self, ty: TyId) -> Ty {
        self.body.c.kind(ty).clone()
    }

    fn form(&self, ty: TyId) -> JsonForm {
        self.forms.form(self.body.c.kind(ty))
    }

    /// The value of the type `ty` that a part of the file stands for.
    fn value(&mut self, data: &Data<'_>, ty: TyId, subject: Subject<'_>, depth: usize) -> Read {
        if depth > DEEPEST {
            return self.wrong(data.span, "lists and objects are nested too deep");
        }
        match self.kind(ty) {
            Ty::Bool => match data.kind {
                Kind::Bool(value) => Ok(self.constant(Const::Bool(value), ty)),
                Kind::Plain(ref word) if matches!(&**word, "true" | "false") => {
                    Ok(self.constant(Const::Bool(word == "true"), ty))
                }
                _ => self.expected("`true` or `false`", data, subject),
            },
            Ty::Int(int) => self.int(data, int, ty, subject),
            Ty::Dim(Dim::Bytes) => self.int(data, IntTy::I64, ty, subject),
            Ty::Float | Ty::Dim(_) => {
                let value = self.float(data, subject)?;
                Ok(self.constant(Const::Float(value), ty))
            }
            Ty::Float32 => {
                let value = self.float(data, subject)?;
                Ok(self.constant(Const::Float(f64::from(value as f32)), ty))
            }
            Ty::Char | Ty::Str | Ty::Color => self.text(data, ty, subject),
            Ty::Optional(inner) => match data.kind {
                // A `Json` can be `null` itself.
                Kind::Null if self.form(inner) != JsonForm::Any => {
                    Ok(self.make(ExprKind::None, ty))
                }
                _ => {
                    let value = self.value(data, inner, subject, depth)?;
                    Ok(self.make(ExprKind::Some(Box::new(value)), ty))
                }
            },
            Ty::Refined(id) => {
                let base = self.body.c.program.refined[id].base;
                let value = self.value(data, base, subject, depth)?;
                Ok(self.refined(value, id, ty, data.span, subject))
            }
            Ty::Tuple(types) => self.tuple(data, &types, ty, subject, depth),
            Ty::List(item) if *self.body.c.kind(item) == Ty::Int(IntTy::U8) => {
                self.bytes(data, item, ty, subject)
            }
            Ty::List(item) | Ty::Set(item) => {
                let Kind::List(items) = &data.kind else {
                    return self.expected("a list", data, subject);
                };
                let all = items
                    .iter()
                    .map(|data| self.value(data, item, subject.item(), depth + 1));
                // All of them, for what is wrong in the others.
                let all: Vec<Read> = all.collect();
                let all = all.into_iter().collect::<Read<Vec<Expr>>>()?;
                Ok(self.make(ExprKind::List(all), ty))
            }
            Ty::Map(key, item) => self.map(data, key, item, ty, subject, depth),
            Ty::Struct(id, args) => match self.form(ty) {
                JsonForm::Parts => self.structure(data, id, &args, ty, subject, depth),
                JsonForm::Rest => {
                    let values = self.body.c.parts_of(ty)[0];
                    let values = self.value(data, values, subject, depth)?;
                    Ok(self.make(ExprKind::Struct(vec![values]), ty))
                }
                form => self.moment(data, form, ty, subject),
            },
            Ty::Enum(id, _) if self.form(ty) == JsonForm::Any => self.any(data, id, ty, depth),
            Ty::Enum(id, args) => self.variant(data, id, &args, ty, subject, depth),
            Ty::Opaque(_) if self.body.c.is_picture(ty) => {
                let address = self.string(data, subject)?;
                let (file, call) = (self.file, self.call);
                let picture = self
                    .body
                    .picture_of_file(file, address, data.span, ty, call);
                picture.map_err(|problem| {
                    self.report(*problem);
                    Wrong
                })
            }
            // Reported where the type is written.
            _ => Err(Wrong),
        }
    }

    /// A `Json`.
    fn any(&mut self, data: &Data<'_>, id: EnumId, ty: TyId, depth: usize) -> Read {
        let case = match data.kind {
            Kind::Null => {
                return Ok(self.make(ExprKind::Variant(JsonCase::Null as u32, Vec::new()), ty));
            }
            Kind::Bool(_) => JsonCase::Bool,
            Kind::Number(_) => JsonCase::Number,
            Kind::Text(_) | Kind::Plain(_) => JsonCase::Text,
            Kind::List(_) => JsonCase::List,
            Kind::Object(_) => JsonCase::Object,
        } as u32;
        let part = self.body.c.program.enums[id].cases[case as usize].payload[0].1;
        let value = self.value(data, part, Subject::Item(None), depth)?;
        Ok(self.make(ExprKind::Variant(case, vec![value]), ty))
    }

    /// An `Instant`, a `Date` or a `Time`.
    fn moment(&mut self, data: &Data<'_>, form: JsonForm, ty: TyId, subject: Subject<'_>) -> Read {
        let text = self.string(data, subject)?;
        let small = |value: i32| Const::Int(value.into());
        let parts = match form {
            JsonForm::Instant => parse_instant(text).map(|ms| vec![Const::Float(ms)]),
            JsonForm::Date => {
                parse_date(text).map(|(year, month, day)| [year, month, day].map(small).to_vec())
            }
            _ => parse_time(text).map(|s| [s / 3600, s / 60 % 60, s % 60].map(small).to_vec()),
        };
        let Some(parts) = parts else {
            let wanted = match form {
                JsonForm::Instant => "a moment such as 2026-12-25T09:30:00.250Z",
                JsonForm::Date => "a day such as 2026-12-25",
                _ => "a time such as 09:30:00",
            };
            return self.wrong(data.span, format!("{subject} has to be {wanted}"));
        };
        let types = self.body.c.parts_of(ty);
        let parts = parts.into_iter().zip(types);
        let parts = parts.map(|(part, ty)| self.constant(part, ty)).collect();
        Ok(self.make(ExprKind::Struct(parts), ty))
    }

    fn int(&mut self, data: &Data<'_>, int: IntTy, ty: TyId, subject: Subject<'_>) -> Read {
        let written = match &data.kind {
            Kind::Number(written) => written,
            Kind::Plain(written) if parse_float(written).is_some() => written,
            _ => return self.expected("a number", data, subject),
        };
        let (least, greatest) = int.range();
        match parse_whole(written).filter(|value| (least..=greatest).contains(value)) {
            Some(value) => Ok(self.constant(Const::Int(value), ty)),
            None if parse_whole(written).is_some() => self.wrong(
                data.span,
                format!("{subject} has to be from {least} to {greatest}"),
            ),
            None => self.wrong(data.span, format!("{subject} has to be a whole number")),
        }
    }

    fn float(&mut self, data: &Data<'_>, subject: Subject<'_>) -> Read<f64> {
        match &data.kind {
            Kind::Number(number) => Ok(number.parse().unwrap_or(f64::NAN)),
            Kind::Plain(number) => match parse_float(number) {
                Some(number) => Ok(number),
                None => self.expected("a number", data, subject),
            },
            _ => self.expected("a number", data, subject),
        }
    }

    /// The characters of a text.
    fn string<'d>(&mut self, data: &'d Data<'_>, subject: Subject<'_>) -> Read<&'d str> {
        match &data.kind {
            Kind::Text(text) | Kind::Plain(text) => Ok(text),
            _ => self.expected("a text", data, subject),
        }
    }

    fn text(&mut self, data: &Data<'_>, ty: TyId, subject: Subject<'_>) -> Read {
        let text = self.string(data, subject)?;
        let value = match self.kind(ty) {
            Ty::Str => Const::Str(Symbol::new(text)),
            Ty::Color => match parse_color(text) {
                Some(color) => Const::Color(color),
                None => {
                    let message = format!("{subject} has to be a color such as \"#ff8000\"");
                    return self.wrong(data.span, message);
                }
            },
            _ => {
                let mut chars = text.chars();
                match (chars.next(), chars.next()) {
                    (Some(one), None) => Const::Char(one),
                    _ => {
                        return self
                            .wrong(data.span, format!("{subject} has to be a single character"));
                    }
                }
            }
        };
        Ok(self.constant(value, ty))
    }

    /// A value of a refinement type, whose condition is looked at when all constants are known.
    fn refined(
        &mut self,
        value: Expr,
        id: RefinedId,
        ty: TyId,
        span: Span,
        subject: Subject<'_>,
    ) -> Expr {
        let checker = &mut *self.body.c;
        let refined = &checker.program.refined[id];
        let name = refined.name;
        let condition = checker.condition_text(id);
        let message = format!("{subject} has to be a `{name}`, which is only for `{condition}`");
        checker.pending_proofs.push(PendingProof {
            conditions: vec![refined.condition],
            value: value.clone(),
            otherwise: Diagnostic::error("asset.content", span, message.clone())
                .label(self.call, "read here"),
            wrong: message,
        });
        self.make(ExprKind::Convert(Conversion::Refine, Box::new(value)), ty)
    }

    fn bytes(&mut self, data: &Data<'_>, item: TyId, ty: TyId, subject: Subject<'_>) -> Read {
        let Kind::List(items) = &data.kind else {
            return self.expected("a list", data, subject);
        };
        let mut bytes = Vec::with_capacity(items.len());
        for data in items {
            let byte = self.int(data, IntTy::U8, item, subject.item());
            if let Ok(Expr {
                kind: ExprKind::Const(Const::Int(byte)),
                ..
            }) = byte
            {
                bytes.push(byte as u8);
            }
        }
        if bytes.len() < items.len() {
            return Err(Wrong);
        }
        Ok(self.constant(Const::Bytes(bytes.into()), ty))
    }

    fn tuple(
        &mut self,
        data: &Data<'_>,
        types: &[TyId],
        ty: TyId,
        subject: Subject<'_>,
        depth: usize,
    ) -> Read {
        let count = types.len();
        let Kind::List(items) = &data.kind else {
            return self.expected("a list", data, subject);
        };
        let parts = items.iter().zip(types);
        let parts = parts.map(|(data, ty)| self.value(data, *ty, subject.item(), depth + 1));
        let parts: Vec<Read> = parts.collect();
        if items.len() < count {
            let message = format!("{subject} has to have {count} items, and these are too few");
            return self.wrong(data.span, message);
        }
        if let Some(first) = items.get(count) {
            self.report(Diagnostic::warning(
                "asset.content",
                first.span,
                format!("{subject} has {count} items, so nobody reads this one"),
            ));
        }
        let parts = parts.into_iter().collect::<Read<Vec<Expr>>>()?;
        Ok(self.make(ExprKind::Tuple(parts), ty))
    }

    fn map(
        &mut self,
        data: &Data<'_>,
        key: TyId,
        item: TyId,
        ty: TyId,
        subject: Subject<'_>,
        depth: usize,
    ) -> Read {
        let Kind::Object(entries) = &data.kind else {
            return self.expected("an object", data, subject);
        };
        self.look_for_twice(entries, |_| true);
        self.entries(entries.iter(), key, item, ty, depth)
    }

    /// These entries as a map of the type `ty`.
    fn entries<'d>(
        &mut self,
        entries: impl Iterator<Item = &'d Entry<'d>>,
        key: TyId,
        item: TyId,
        ty: TyId,
        depth: usize,
    ) -> Read {
        let entries = entries.map(|entry| {
            let key = self.key(entry, &entry.name, key);
            let subject = Subject::Named(&entry.name);
            let value = self.value(&entry.value, item, subject, depth + 1);
            Ok((key?, value?))
        });
        let entries: Vec<Read<(Expr, Expr)>> = entries.collect();
        let entries = entries.into_iter().collect::<Read<Vec<_>>>()?;
        Ok(self.make(ExprKind::Map(entries), ty))
    }

    fn key(&mut self, entry: &Entry<'_>, name: &str, ty: TyId) -> Read {
        match self.kind(ty) {
            Ty::Refined(id) => {
                let base = self.body.c.program.refined[id].base;
                let key = self.key(entry, name, base)?;
                Ok(self.refined(key, id, ty, entry.span, Subject::Named(name)))
            }
            Ty::Str => Ok(self.constant(Const::Str(Symbol::new(name)), ty)),
            Ty::Int(int) => {
                let (least, greatest) = int.range();
                let key = if int == IntTy::U64 {
                    name.parse::<u64>().ok().map(i128::from)
                } else {
                    parse_int(name, least as i64, greatest as i64).map(i128::from)
                };
                match key {
                    Some(key) => Ok(self.constant(Const::Int(key), ty)),
                    None => self.wrong(
                        entry.span,
                        format!(
                            "the key `{name}` has to be a whole number from {least} to {greatest}"
                        ),
                    ),
                }
            }
            Ty::Enum(id, _) => {
                let case = self.case(id, name, entry.span)?;
                Ok(self.make(ExprKind::Variant(case, Vec::new()), ty))
            }
            _ => Err(Wrong),
        }
    }

    /// Warns of entries that don't count, because there is another one with their name.
    fn look_for_twice(&mut self, entries: &[Entry<'_>], is_known: impl Fn(&str) -> bool) {
        let mut last = Map::default();
        for entry in entries {
            if let Some(first) = last.insert(&*entry.name, entry.span)
                && is_known(&entry.name)
            {
                let message = format!(
                    "`{}` is there again below, and only the last one counts",
                    entry.name
                );
                self.report(
                    Diagnostic::warning("asset.content", first, message)
                        .label(entry.span, "this one counts"),
                );
            }
        }
    }

    fn structure(
        &mut self,
        data: &Data<'_>,
        id: StructId,
        args: &[TyId],
        ty: TyId,
        subject: Subject<'_>,
        depth: usize,
    ) -> Read {
        let Kind::Object(entries) = &data.kind else {
            return self.expected("an object", data, subject);
        };
        let of = &self.body.c.program.structs[id];
        let (shown, names) = (of.name, of.fields.iter().map(|field| field.name));
        let names: Vec<Cow<'static, str>> = names.map(|name| name.as_str().into()).collect();
        let types = self.body.c.parts_of(ty);
        let fields: Vec<_> = names.into_iter().zip(types).collect();
        let owner = shown.as_str();
        let rest = fields
            .iter()
            .position(|(_, ty)| self.form(*ty) == JsonForm::Rest);
        let default = |reader: &mut Self, field: usize, ty| {
            let of = reader.body.c.structs[id].ast;
            of.fields[field].default.is_some().then(|| {
                let of = DefaultOf::Field(id, field as u32);
                reader.body.use_default(of, args, ty, reader.call)
            })
        };
        let values = self.parts(data, entries, &fields, rest, owner, depth, default)?;
        Ok(self.make(ExprKind::Struct(values), ty))
    }

    /// A `Rest` with these entries.
    fn rest(&mut self, entries: &[&Entry<'_>], ty: TyId, depth: usize) -> Read {
        let values = self.body.c.parts_of(ty)[0];
        let Ty::Map(key, item) = self.kind(values) else {
            return Err(Wrong);
        };
        let values = self.entries(entries.iter().copied(), key, item, values, depth)?;
        Ok(self.make(ExprKind::Struct(vec![values]), ty))
    }

    /// The values for names, of a struct or a case. The field `rest` gets what no other one has. `default` gives what a missing one is.
    #[allow(clippy::too_many_arguments)]
    fn parts(
        &mut self,
        data: &Data<'_>,
        entries: &[Entry<'_>],
        fields: &[(Cow<'static, str>, TyId)],
        rest: Option<usize>,
        owner: &str,
        depth: usize,
        default: impl Fn(&mut Self, usize, TyId) -> Option<Expr>,
    ) -> Read<Vec<Expr>> {
        let place = |name: &str| {
            let mut fields = fields.iter().enumerate();
            fields.position(|(at, (field, _))| Some(at) != rest && field == name)
        };
        self.look_for_twice(entries, |name| rest.is_some() || place(name).is_some());
        let mut found: Vec<Option<&Data<'_>>> = vec![None; fields.len()];
        let mut unknown = Vec::new();
        for entry in entries {
            match place(&entry.name) {
                Some(place) => found[place] = Some(&entry.value),
                None => unknown.push(entry),
            }
        }
        let mut is_right = true;
        let mut values = Vec::with_capacity(fields.len());
        let mut missing: Vec<&str> = Vec::new();
        for (at, (name, ty)) in fields.iter().enumerate() {
            if Some(at) == rest {
                let value = self.rest(&std::mem::take(&mut unknown), *ty, depth).ok();
                is_right &= value.is_some();
                values.extend(value);
                continue;
            }
            // Nothing behind a name in the head of a text is as good as no name.
            let is_empty = |data: &Data<'_>| self.format == Format::Head && data.kind == Kind::Null;
            let read = |reader: &mut Self, data| {
                let value = reader.value(data, *ty, Subject::Named(name), depth + 1);
                value.ok()
            };
            let value = match found[at] {
                Some(data) if !is_empty(data) => read(self, data),
                empty => match default(self, at, *ty) {
                    Some(value) => Some(value),
                    None if matches!(self.body.c.kind(*ty), Ty::Optional(_)) => {
                        Some(self.make(ExprKind::None, *ty))
                    }
                    None => empty.map_or_else(
                        || {
                            missing.push(name);
                            None
                        },
                        |data| read(self, data),
                    ),
                },
            };
            is_right &= value.is_some();
            values.extend(value);
        }
        // A name with a mistake in it is one problem, and not two.
        for entry in unknown {
            let free = fields
                .iter()
                .zip(&found)
                .filter(|(_, found)| found.is_none());
            let free = free.map(|((name, _), _)| &**name);
            let better = crate::suggest::similar(&entry.name, free);
            let needed = better.and_then(|name| missing.iter().position(|other| *other == name));
            let name = &entry.name;
            let mut problem = match needed.map(|at| missing.remove(at)) {
                Some(better) => {
                    let message =
                        format!("`{owner}` has no field `{name}`, and `{better}` is missing");
                    Diagnostic::error("asset.content", entry.span, message)
                }
                None => {
                    let message = format!("`{owner}` has no field `{name}`, so nobody reads this");
                    Diagnostic::warning("asset.content", entry.span, message)
                }
            };
            if let Some(better) = better {
                problem = problem.fix(
                    FixStatus::Likely,
                    format!("write `{better}`"),
                    entry.span,
                    self.written_name(better),
                );
            }
            self.report(problem);
        }
        if !missing.is_empty() {
            let names = crate::text::list_of_names(missing.iter());
            let message = format!("there is no {names} here, which a `{owner}` needs");
            return self.wrong(data.span, message);
        }
        if is_right { Ok(values) } else { Err(Wrong) }
    }

    /// A name as it stands in the file.
    fn written_name(&self, name: &str) -> String {
        match self.format {
            Format::Json => format!("{name:?}"),
            Format::Toml | Format::Head => name.to_owned(),
        }
    }

    /// The case with a name.
    fn case(&mut self, id: EnumId, name: &str, span: Span) -> Read<u32> {
        let of = &self.body.c.program.enums[id];
        let names: Vec<&'static str> = of.cases.iter().map(|case| case.name.as_str()).collect();
        if let Some(case) = names.iter().position(|case| *case == name) {
            return Ok(case as u32);
        }
        let mut problem = Diagnostic::error(
            "asset.content",
            span,
            format!("`{}` has no case `{name}`", of.name),
        );
        problem = match crate::suggest::similar(name, names.iter().copied()) {
            Some(better) => problem.fix(
                FixStatus::Likely,
                format!("write `{better}`"),
                span,
                match self.format {
                    Format::Head => better.to_owned(),
                    Format::Json | Format::Toml => format!("{better:?}"),
                },
            ),
            None => problem.note(format!(
                "the cases are {}",
                crate::text::list_of_names(names.iter())
            )),
        };
        self.report(problem);
        Err(Wrong)
    }

    fn variant(
        &mut self,
        data: &Data<'_>,
        id: EnumId,
        args: &[TyId],
        ty: TyId,
        subject: Subject<'_>,
        depth: usize,
    ) -> Read {
        let entries = match &data.kind {
            Kind::Text(name) | Kind::Plain(name) => {
                let case = self.case(id, name, data.span)?;
                if !self.payload(id, case, args).is_empty() {
                    let message = format!("`{name}` needs values");
                    return self.wrong(data.span, message);
                }
                return Ok(self.make(ExprKind::Variant(case, Vec::new()), ty));
            }
            Kind::Object(entries) => entries,
            _ => {
                let mut cases = self.body.c.program.enums[id].cases.iter();
                let is_plain = cases.all(|case| case.payload.is_empty());
                let wanted = if is_plain {
                    "a text"
                } else {
                    "a text or an object"
                };
                return self.expected(wanted, data, subject);
            }
        };
        let Some(first) = entries.first() else {
            return self.wrong(data.span, "this is empty, and has to name a case");
        };
        let case = self.case(id, &first.name, first.span)?;
        let payload = self.payload(id, case, args);
        let name = &*first.name;
        if payload.is_empty() {
            let message = format!("`{name}` has no values, so it is written as a text");
            return self.wrong(first.span, message);
        }
        if let Some(other) = entries.iter().find(|entry| entry.name != first.name) {
            self.report(Diagnostic::warning(
                "asset.content",
                other.span,
                format!("the case is `{name}`, so nobody reads this"),
            ));
        }
        self.look_for_twice(entries, |other| other == name);
        let last = entries.iter().rfind(|entry| entry.name == first.name);
        let value = &last.unwrap_or(first).value;
        let parts = match &payload[..] {
            [(None, ty)] => vec![self.value(value, *ty, Subject::Named(name), depth + 1)?],
            _ => {
                let Kind::Object(entries) = &value.kind else {
                    return self.expected("an object", value, Subject::Named(name));
                };
                let fields = payload.iter().enumerate();
                let fields = fields.map(|(at, (name, ty))| match name {
                    Some(name) => (name.as_str().into(), *ty),
                    None => (at.to_string().into(), *ty),
                });
                let fields: Vec<(Cow<'static, str>, TyId)> = fields.collect();
                let default = |reader: &mut Self, part: usize, ty| {
                    let of = &reader.body.c.enums[id].ast?.cases[case as usize].payload;
                    of[part].default.as_ref()?;
                    let of = DefaultOf::Part(id, case, part as u32);
                    Some(reader.body.use_default(of, args, ty, reader.call))
                };
                self.parts(value, entries, &fields, None, name, depth + 1, default)?
            }
        };
        Ok(self.make(ExprKind::Variant(case, parts), ty))
    }

    fn payload(&mut self, id: EnumId, case: u32, args: &[TyId]) -> Vec<(Option<Symbol>, TyId)> {
        let payload = self.body.c.program.enums[id].cases[case as usize]
            .payload
            .clone();
        let parts = payload.into_iter();
        parts
            .map(|(name, ty)| (name, self.body.c.subst(ty, args, None)))
            .collect()
    }
}
