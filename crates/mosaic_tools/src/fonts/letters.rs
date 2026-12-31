//! Which letters a program can show, and which fonts it uses, so that what it brings along has nothing more.
//!
//! A text that is shown was a text or a letter in the program before, so this collects all of them: constants, numbers, and what the library writes
//! in the languages of the program. Where they go doesn't matter. What comes from outside, such as what people type, can have any letter.
//!
//! **What isn't listed here can give any letter too.** Something new in the library makes fonts larger that way, and never leaves out a letter.

use std::collections::{BTreeSet, HashSet};

use mosaic_abi::{NodeKind, PropId};
use mosaic_font::Letters;
use mosaic_ir::const_intrinsics::dimension_to_string;
use mosaic_ir::intrinsics::normalized;
use mosaic_ir::outside::FromOutside;
use mosaic_ir::visit::Visitor;
use mosaic_ir::visit::read::{
    walk_cell, walk_component, walk_expr, walk_node, walk_program, walk_stmt,
};
use mosaic_ir::{
    Attr, BlockId, Cell, CellKind, Code, CompKind, Component, Const, Conversion, Expr, ExprKind,
    FuncBody, FuncId, Handler, HandlerEvent, JsonOp, LocalId, Node, Pattern, PlaceStep, Program,
    ServiceId, Stmt, StmtKind, StructId, Ty, TyId,
};
use mosaic_locale::data;

use super::{Font, is_same};

#[cfg(test)]
mod truth;

/// What a program shows with its fonts.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Shown {
    /// The letters that are in the program.
    pub letters: Letters,
    /// Why there can be any others, as the end of a sentence that says so: `people can type text`. Without one, there are none.
    pub others: Option<String>,
    /// The names of the families that it asks for. `None` if a name is only made while it runs.
    pub families: Option<BTreeSet<String>>,
}

/// The letters that a program can show, or `None` if they aren't known. It is one that was optimized, so that nothing is in it that isn't used.
pub fn letters(program: &Program) -> Option<Letters> {
    Shown::of(program).only().cloned()
}

impl Shown {
    /// Looks at a program after `mono` and `opt`.
    pub fn of(program: &Program) -> Self {
        let mut look = Look::new(program);
        // `on stop(problem)` gets a text too, but nothing is shown after it.
        walk_program(&mut look, program);
        look.functions();
        look.app();
        look.shown
    }

    /// The letters, if there can be no others.
    pub fn only(&self) -> Option<&Letters> {
        self.others.is_none().then_some(&self.letters)
    }

    /// The names that the program asks for, each by itself: a family can be several with commas between them, of which the first that is there
    /// is used. `None` if they aren't known.
    pub fn asked(&self) -> Option<Vec<&str>> {
        let families = self.families.as_ref()?;
        let names = families.iter().flat_map(|names| names.split(','));
        Some(names.map(str::trim).collect())
    }

    /// Whether a font is asked for by one of its names.
    pub fn uses(&self, font: &Font) -> bool {
        self.asked().is_none_or(|asked| {
            let mut names = font.face.families.iter();
            names.any(|name| asked.iter().any(|family| is_same(family, name)))
        })
    }

    fn outside(&mut self, why: impl Into<String>) {
        self.others.get_or_insert_with(|| why.into());
    }

    fn add(&mut self, text: &str) {
        self.letters.extend(text.chars());
    }
}

/// The letters that people who read these languages type and write: the blocks of Unicode that they are in, and what is on every keyboard.
///
/// Of Chinese, Japanese and Korean, only the few that the library itself writes are in it.
pub fn usual(languages: &[&str]) -> Letters {
    let mut letters = Letters::new();
    letters.add_all(' '..='~');
    let mut has_table = false;
    for table in languages.iter().filter_map(|tag| data::table(tag)) {
        letters.extend(table.chars().filter(|c| !c.is_control()));
        has_table = true;
    }
    if !has_table {
        let table = data::table("en").unwrap_or_default();
        letters.extend(table.chars().filter(|c| !c.is_control()));
    }
    // The tables have no word with each letter of an alphabet: in the German one is no `ß`.
    let blocks: BTreeSet<u32> = letters
        .iter()
        .filter(|c| c.is_alphabetic() && ('\u{80}'..'\u{3000}').contains(c))
        .map(|c| u32::from(c) & !0x7F)
        .collect();
    for block in blocks {
        let all = (block..block + 0x80).filter_map(char::from_u32);
        letters.extend(all.filter(|c| !c.is_control()));
    }
    letters.extend("‘’“”„«»–—…•".chars());
    add_both_cases(&mut letters);
    letters
}

fn add_both_cases(letters: &mut Letters) {
    let all: Vec<char> = letters.iter().collect();
    for c in all {
        letters.extend(c.to_lowercase());
        letters.extend(c.to_uppercase());
        match c {
            // At the end of a word.
            'Σ' => letters.add('ς'),
            // `SS` isn't the only form.
            'ß' => letters.add('ẞ'),
            _ => {}
        }
    }
}

/// What a number can have as a text.
const NUMBER: &str = "0123456789-+.eInfinityNaN∞";

/// What the result of a function of the library has.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Gives {
    /// Nothing that it didn't get.
    Same,
    /// These letters.
    These(&'static str),
    /// What is in the tables for the languages, and digits.
    Language,
    /// Names from the program, and signs.
    Json,
    /// Anything.
    Any,
}

/// What a function has in its result, for those whose result can have text. `None` if nobody has said it.
fn gives(name: &str) -> Option<Gives> {
    Some(match name {
        "encode" | "json.encode" => Gives::Json,
        "color.hex" => Gives::These("#0123456789abcdef"),
        // Its path is in the program already. What a target adds is a folder, a number that stands for the content, or letters written as `%C3`.
        "asset_address" => Gives::These(
            "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_.~:/?#[]@!$&'()*+,;=%",
        ),
        "date_iso" | "decimal" | "float.fixed" | "instant_iso" | "read_number" | "time_iso" => {
            Gives::These("0123456789-+.:TZInfinityNaN")
        }
        "locale.current" | "locale_tag" | "system.language" | "system.platform" => {
            Gives::These("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789-_")
        }
        "ago_text" | "compact_text" | "date_text" | "dates_text" | "days_ago_text"
        | "duration_text" | "list_text" | "locale_name" | "moment_text" | "money_text"
        | "month_text" | "number_text" | "percent_text" | "time_text" | "times_text"
        | "unit_text" | "weekday_text" => Gives::Language,
        "decode_picture"
        | "encode_picture"
        | "location.allowed"
        | "location.measured"
        | "next_turn"
        | "pad_port.axes"
        | "until_holds"
        | "first_of"
        | "func.once"
        | "in_background"
        | "list.at"
        | "list.concat"
        | "list.filled"
        | "list.get"
        | "list.insert"
        | "list.join"
        | "list.map_async"
        | "list.push"
        | "list.remove"
        | "list.slice"
        | "map.get"
        | "map.keys"
        | "map.remove"
        | "map.values"
        | "router.view"
        | "set.from"
        | "set.to_list"
        | "string.chars"
        | "string.from_chars"
        | "string.graphemes"
        // `Look::functions` adds the other case.
        | "string.lower"
        | "string.replace"
        | "string.slice"
        | "string.split"
        | "string.trim"
        | "string.upper" => Gives::Same,
        // With what the system says about it.
        "camera.news"
        | "camera.shoot"
        | "char.from_code"
        | "cli.chunk"
        | "cli.given"
        | "clipboard.read_text"
        | "decode"
        | "doorway.hear"
        | "files.alter"
        | "files.append"
        | "files.choose"
        | "files.entries"
        | "files.entry"
        | "files.pick"
        | "files.read"
        | "files.read_bytes"
        | "files.read_part"
        | "files.remove"
        | "files.whole_path"
        | "files.write"
        | "files.write_bytes"
        | "http.exchange"
        | "http.hear"
        | "http.open"
        | "json.decode"
        | "microphone.news"
        // With the name of the gamepad.
        | "pad_port.next"
        | "random.fresh"
        | "storage.get"
        | "string.from_bytes"
        | "tape.news"
        | "vault.get"
        | "vault.remove"
        | "vault.set"
        | "window.menu_choice"
        | "wire.open"
        | "wire.receive" => Gives::Any,
        _ => return None,
    })
}

struct Look<'p> {
    program: &'p Program,
    shown: Shown,
    /// `Font` of the library, and the place of its `family`.
    font: Option<(StructId, u32)>,
    /// Functions that a component or a service has. That alone is no use of them.
    listed: HashSet<FuncId>,
    called: HashSet<FuncId>,
    /// Functions of services that are called.
    asked: HashSet<(ServiceId, u32)>,
    in_code: bool,
}

impl<'p> Look<'p> {
    fn new(program: &'p Program) -> Self {
        let lang = &program.lang.structs;
        let font = lang.iter().find(|(name, _)| name == "Font").map(|f| f.1);
        let services = program.services.iter().flat_map(|s| &s.methods);
        let members = program.comps.iter().flat_map(|comp| {
            let of_service = comp.implements.iter().flat_map(|i| &i.methods);
            of_service.chain(comp.funcs.iter().map(|(_, func)| func))
        });
        Self {
            program,
            shown: Shown {
                families: Some(BTreeSet::new()),
                ..Shown::default()
            },
            font: font.and_then(|id| {
                let mut fields = program.structs[id].fields.iter();
                Some((id, fields.position(|field| field.name == "family")? as u32))
            }),
            listed: services.chain(members).copied().collect(),
            called: HashSet::new(),
            asked: HashSet::new(),
            in_code: false,
        }
    }

    /// Whether something in a value of this type is what somebody looks for, or in what its functions give. A type can have itself in it.
    fn has(&self, ty: TyId, is_it: &mut dyn FnMut(&Ty) -> bool) -> bool {
        let program = self.program;
        let (mut open, mut seen) = (vec![ty], HashSet::new());
        while let Some(ty) = open.pop() {
            if !seen.insert(ty) {
                continue;
            }
            let ty = program.types.get(ty);
            if is_it(ty) {
                return true;
            }
            match ty {
                Ty::Optional(of)
                | Ty::List(of)
                | Ty::Set(of)
                | Ty::Task(of)
                | Ty::Func { ret: of, .. } => open.push(*of),
                Ty::Map(key, value) => open.extend([*key, *value]),
                Ty::Tuple(parts) => open.extend(parts),
                Ty::Refined(id) => open.push(program.refined[*id].base),
                Ty::Struct(id, args) => {
                    open.extend(args);
                    open.extend(program.structs[*id].fields.iter().map(|field| field.ty));
                }
                Ty::Enum(id, args) => {
                    open.extend(args);
                    let parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                    open.extend(parts.map(|(_, ty)| *ty));
                }
                _ => {}
            }
        }
        false
    }

    /// Whether there can be text in a value.
    fn has_text(&self, ty: TyId) -> bool {
        self.has(ty, &mut |ty| {
            matches!(
                ty,
                Ty::Str | Ty::Char | Ty::Error | Ty::Param(..) | Ty::Rendered(_)
            )
        })
    }

    /// Whether a value has functions that somebody calls with text.
    fn takes_text(&self, ty: TyId) -> bool {
        self.has(ty, &mut |ty| match ty {
            Ty::Func { params, .. } => params.iter().any(|ty| self.has_text(*ty)),
            _ => false,
        })
    }

    /// Nobody knows what a view of the system shows, and in which font.
    fn of_system(&mut self) {
        self.shown.outside("there is a view of the system in it");
        self.shown.families = None;
    }

    fn has_font(&self, ty: TyId) -> bool {
        self.has(
            ty,
            &mut |ty| matches!((ty, self.font), (Ty::Struct(id, _), Some((font, _))) if *id == font),
        )
    }

    /// A value of this type comes from outside.
    fn comes(&mut self, ty: TyId, why: &str) {
        if self.has_text(ty) {
            self.shown.outside(why);
        }
        if self.has_font(ty) {
            self.shown.families = None;
        }
    }

    /// Looks at what is called, now that everything was seen.
    fn functions(&mut self) {
        let program = self.program;
        for comp in &program.comps {
            if let Some(of) = &comp.implements {
                let methods = of.methods.iter().zip(0..);
                let asked = methods.filter(|(_, at)| self.asked.contains(&(of.service, *at)));
                self.called.extend(asked.map(|(func, _)| *func));
            }
        }
        // The functions of the library's own services are written there, too.
        for (service, at) in &self.asked {
            self.called
                .extend(program.services[*service].methods.get(*at as usize));
        }
        let mut called: Vec<FuncId> = self.called.iter().copied().collect();
        called.sort_unstable();
        let mut of_language = Vec::new();
        for id in called {
            let func = &program.funcs[id];
            // Functions that get a function can call it with any text.
            let mut locals = func
                .locals
                .iter()
                .take((func.captures + func.params) as usize);
            match &func.body {
                FuncBody::Extern(..) => {
                    // It can write something itself, in any font.
                    self.shown.families = None;
                    let why = format!("`{}` is written in another language", func.name);
                    if locals.any(|local| self.takes_text(local.ty)) {
                        self.shown.outside(&*why);
                    }
                    self.comes(func.ret, &why);
                }
                FuncBody::Intrinsic(name) => {
                    let name = normalized(name.as_str());
                    if gives(&name) == Some(Gives::Language) {
                        of_language.push(name);
                    } else if self.has_text(func.ret)
                        || locals.any(|local| self.takes_text(local.ty))
                    {
                        self.library(&name);
                    }
                }
                FuncBody::Expr(_) | FuncBody::Kernel(_) | FuncBody::None => {}
            }
        }
        if !of_language.is_empty() {
            self.language(&of_language);
        }
        // Of what is in upper case now, the program can make the lower case, and the other way around.
        for (upper, name) in [
            (true, "string.upper"),
            (false, "string.lower"),
            (true, "string.upper"),
        ] {
            let is_it = |id: &FuncId| matches!(&program.funcs[*id].body, FuncBody::Intrinsic(own) if normalized(own.as_str()) == name);
            if self.called.iter().any(is_it) {
                let all: Vec<char> = self.shown.letters.iter().collect();
                for c in all {
                    if upper {
                        self.shown.letters.extend(c.to_uppercase());
                    } else {
                        self.shown.letters.extend(c.to_lowercase());
                    }
                }
                if !upper && self.shown.letters.has('σ') {
                    // At the end of a word.
                    self.shown.letters.add('ς');
                }
            }
        }
    }

    fn library(&mut self, name: &str) {
        match gives(name) {
            Some(Gives::Same | Gives::Language) => {}
            Some(Gives::These(letters)) => self.shown.add(letters),
            Some(Gives::Json) => self.json(),
            Some(Gives::Any) | None => {
                self.shown.outside(format!("`{name}` can give any text"));
            }
        }
    }

    /// What the library writes in the languages of the program: the tables that a finished program has for it.
    fn language(&mut self, functions: &[String]) {
        let languages: Vec<&str> = self.program.languages.iter().map(|l| l.as_str()).collect();
        let functions: Vec<&str> = functions.iter().map(|name| &**name).collect();
        let words: Vec<&str> = mosaic_ir::locale::words(self.program).into_iter().collect();
        let packed = data::packed(&languages, &functions, &words);
        if functions.contains(&"locale_name") {
            self.shown.add(&packed.rules);
        }
        for (_, table) in &packed.tables {
            self.shown
                .letters
                .extend(table.chars().filter(|c| *c != '\n'));
            // Of other digits only the zero is there, in the line about numbers of the language or of a region, and the others follow it.
            let lines = table.lines().filter(|line| line.starts_with('n'));
            let zeros = lines.flat_map(|line| line.chars().filter(|c| c.is_numeric()));
            for zero in zeros.filter(|c| !c.is_ascii()) {
                let digits = (0..10).filter_map(|digit| char::from_u32(u32::from(zero) + digit));
                self.shown.letters.extend(digits);
            }
        }
        self.shown.add(NUMBER);
        // Between two numbers or words, as `date.rs` and `words.rs` of the tables write them for some languages.
        self.shown.add("\u{A0}-eu");
    }

    /// Everything that JSON has beside the values.
    fn json(&mut self) {
        self.shown.letters.add_all(' '..='~');
        let mut names = Letters::new();
        for of in &self.program.structs {
            names.extend(
                of.fields
                    .iter()
                    .flat_map(|field| field.name.as_str().chars()),
            );
        }
        for case in self.program.enums.iter().flat_map(|of| &of.cases) {
            names.extend(case.name.as_str().chars());
            let parts = case.payload.iter().filter_map(|(name, _)| name.as_ref());
            names.extend(parts.flat_map(|name| name.as_str().chars()));
        }
        // They can be written in another way, such as `firstName`.
        add_both_cases(&mut names);
        self.shown.letters.add_set(&names);
    }

    /// What isn't in the code: titles, and what the address of a page says.
    fn app(&mut self) {
        let Some(app) = &self.program.app else {
            return;
        };
        self.shown.add(&app.title);
        let of_windows = app.windows.iter().flat_map(|window| &window.titles);
        for (_, title) in app.titles.iter().chain(of_windows) {
            self.shown.add(title);
        }
        let comps = app
            .routes
            .iter()
            .map(|route| &self.program.comps[route.comp]);
        let mut types = comps.flat_map(|c| c.props.iter().map(|prop| c.cells[prop.cell].ty));
        if types.any(|ty| self.has_text(ty)) || FromOutside::Push.find(self.program).is_some() {
            self.shown.outside("an address can have any text");
        }
    }

    /// The families that an expression can be the name of.
    fn family(&mut self, name: &Expr) {
        match &name.kind {
            ExprKind::Const(Const::Str(name)) => {
                if let Some(families) = &mut self.shown.families {
                    families.insert(name.as_str().to_owned());
                }
            }
            // It is that of another font.
            ExprKind::Field(of, _) if self.has_font(of.ty) => {}
            ExprKind::If(_, then, Some(or_else)) => {
                self.family(then);
                self.family(or_else);
            }
            ExprKind::Match(_, arms) => arms.iter().for_each(|arm| self.family(&arm.body)),
            ExprKind::Block(_, Some(value)) => self.family(value),
            _ => self.shown.families = None,
        }
    }

    /// What a value of a type has as a text.
    fn as_text(&mut self, ty: TyId) {
        match self.program.types.get(ty) {
            Ty::Str | Ty::Char => {}
            Ty::Bool => self.shown.add("truefalse"),
            Ty::Int(_) | Ty::Float | Ty::Float32 => self.shown.add(NUMBER),
            Ty::Dim(dim) => {
                self.shown.add(NUMBER);
                self.shown.add(&dimension_to_string(*dim, 1.0));
            }
            Ty::Color => self.shown.add("#0123456789abcdef"),
            Ty::Refined(id) => self.as_text(self.program.refined[*id].base),
            _ => self
                .shown
                .outside("a value of the program has a text that isn't known"),
        }
    }

    /// Whether a function does more with the text in one of its parameters than to leave it.
    fn reads_text(&self, func: FuncId, param: LocalId) -> bool {
        struct Reads<'a, 'p>(&'a Look<'p>, LocalId, bool);
        impl Visitor for Reads<'_, '_> {
            fn local(&mut self, id: &LocalId) {
                self.2 |= *id == self.1;
            }
            fn expr(&mut self, e: &Expr) {
                if let ExprKind::Field(of, _) = &e.kind
                    && matches!(&of.kind, ExprKind::Local(id) if *id == self.1)
                    && !self.0.has_text(e.ty)
                {
                    return;
                }
                walk_expr(self, e);
            }
        }
        let mut reads = Reads(self, param, false);
        match &self.program.funcs[func].body {
            FuncBody::Expr(body) => reads.expr(body),
            _ => return true,
        }
        reads.2
    }

    fn within(&mut self, walk: impl FnOnce(&mut Self)) {
        let before = std::mem::replace(&mut self.in_code, true);
        walk(self);
        self.in_code = before;
    }
}

impl Visitor for Look<'_> {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        if self.in_code || !self.listed.contains(id) {
            self.called.insert(*id);
        }
    }

    // What a value is compared with isn't shown.
    fn pattern(&mut self, _: &Pattern) {}

    fn attr(&mut self, attr: &Attr) {
        // Texts that only machines read, or that are drawn without the fonts of the program.
        let is_silent = matches!(
            attr.prop,
            PropId::Href
                | PropId::Id
                | PropId::Shared
                | PropId::Label
                | PropId::Hint
                | PropId::ValueText
        );
        if !is_silent || !matches!(attr.value.expr.kind, ExprKind::Const(_)) {
            self.code(&attr.value);
        }
    }

    fn code(&mut self, code: &Code) {
        self.expr(&code.expr);
    }

    fn stmt(&mut self, stmt: &Stmt) {
        if let StmtKind::Assign(place, value) = &stmt.kind
            && let Some((_, family)) = self.font
            && matches!(place.path.last(), Some(PlaceStep::Field(at)) if *at == family)
            && matches!(self.program.types.get(place.ty), Ty::Str)
        {
            // Of which struct it is a field isn't said here.
            self.family(value);
        }
        walk_stmt(self, stmt);
    }

    fn expr(&mut self, e: &Expr) {
        // Every kind is named, so that a new one has to be thought about here.
        match &e.kind {
            ExprKind::Const(Const::Str(text)) => self.shown.add(text.as_str()),
            ExprKind::Const(Const::Char(c)) => self.shown.letters.add(*c),
            ExprKind::Struct(fields) => {
                if let (Ty::Struct(id, _), Some((font, family))) =
                    (self.program.types.get(e.ty), self.font)
                    && *id == font
                {
                    for (field, at) in fields.iter().zip(0..) {
                        if at == family {
                            self.family(field);
                        }
                        if at != family || !matches!(field.kind, ExprKind::Const(_)) {
                            self.expr(field);
                        }
                    }
                    return;
                }
            }
            ExprKind::Convert(Conversion::ToString, of) => self.as_text(of.ty),
            ExprKind::CallService(service, method, _) => {
                self.asked.insert((*service, *method));
            }
            ExprKind::Json(JsonOp::Encode, _) => self.json(),
            ExprKind::Json(JsonOp::Decode, _) => self.comes(e.ty, "JSON can have any text"),
            ExprKind::Panic(message) if matches!(message.kind, ExprKind::Const(_)) => return,
            ExprKind::Render(_)
            | ExprKind::Quantifier(_)
            | ExprKind::SpecAttr(..)
            | ExprKind::SpecCall(..)
            | ExprKind::SpecSelf
            | ExprKind::SpecStateIs(..)
            | ExprKind::CallTrait { .. }
            | ExprKind::Error => self.shown.outside("it isn't a finished program"),
            ExprKind::Const(_)
            | ExprKind::Local(_)
            | ExprKind::Cell(_)
            | ExprKind::Global(_)
            | ExprKind::Token(_)
            | ExprKind::Unary(..)
            | ExprKind::Binary(..)
            | ExprKind::And(..)
            | ExprKind::Or(..)
            | ExprKind::Convert(..)
            | ExprKind::Field(..)
            | ExprKind::Tuple(_)
            | ExprKind::Variant(..)
            | ExprKind::None
            | ExprKind::Some(_)
            | ExprKind::List(_)
            | ExprKind::Map(_)
            | ExprKind::Concat(_)
            | ExprKind::Call(..)
            | ExprKind::CallMut(..)
            | ExprKind::CallValue(..)
            | ExprKind::ServiceCell(..)
            | ExprKind::Emit(..)
            | ExprKind::Reload(_)
            | ExprKind::Closure(..)
            | ExprKind::Background(..)
            | ExprKind::Known(_)
            | ExprKind::Block(..)
            | ExprKind::If(..)
            | ExprKind::Match(..)
            | ExprKind::Is(..)
            | ExprKind::Try { .. }
            | ExprKind::Await(_)
            | ExprKind::Spawn(_)
            | ExprKind::Panic(_)
            | ExprKind::CheckRefined(..)
            | ExprKind::ViewBlock(_)
            | ExprKind::MakeView(_)
            | ExprKind::MakeService(..) => {}
        }
        self.within(|look| walk_expr(look, e));
    }

    fn node(&mut self, block: BlockId, node: &Node) {
        match node.kind {
            NodeKind::TextInput => {
                // What stands for each letter of a password.
                self.shown.letters.add('•');
                self.shown.outside("people can type text");
            }
            NodeKind::Platform => self.of_system(),
            NodeKind::Row
            | NodeKind::Column
            | NodeKind::Box
            | NodeKind::Grid
            | NodeKind::Flow
            | NodeKind::Scroll
            | NodeKind::Text
            | NodeKind::Span
            | NodeKind::Image
            | NodeKind::Icon
            | NodeKind::Layer
            | NodeKind::Canvas
            | NodeKind::SceneView
            | NodeKind::Group
            | NodeKind::Mesh
            | NodeKind::Lamp
            | NodeKind::Stroke
            | NodeKind::Pin
            | NodeKind::Backdrop
            | NodeKind::Figure
            | NodeKind::Limb
            | NodeKind::Custom => {}
        }
        walk_node(self, block, node);
    }

    fn handler(&mut self, handler: &Handler) {
        if let HandlerEvent::Scene(_) = handler.event {
            let func = &self.program.funcs[handler.func];
            let params = func.captures..func.captures + func.params;
            for param in params.map(LocalId) {
                if self.has_text(func.locals[param].ty) && self.reads_text(handler.func, param) {
                    self.shown.outside("people can type text");
                }
            }
        }
        self.within(|look| look.func_id(&handler.func, None));
    }

    fn cell_decl(&mut self, cell: &Cell) {
        match &cell.kind {
            CellKind::Environment(name) if *name == "locale" => self.library("locale.current"),
            CellKind::Environment(_) => {
                self.comes(cell.ty, "something around the program has a text");
            }
            CellKind::Prop
            | CellKind::State(_)
            | CellKind::Computed(_)
            | CellKind::Async { .. }
            | CellKind::LastValue(_)
            | CellKind::Context(_)
            | CellKind::Service(..)
            | CellKind::Item
            | CellKind::Bound
            | CellKind::Let(_)
            | CellKind::SlotParam
            | CellKind::SelfWidth
            | CellKind::SelfHeight
            | CellKind::SelfIs(_) => {}
        }
        walk_cell(self, cell);
    }

    fn component(&mut self, comp: &Component) {
        match comp.kind {
            CompKind::Platform(_) => self.of_system(),
            CompKind::View
            | CompKind::Service
            | CompKind::Gesture { .. }
            | CompKind::Layout(_)
            | CompKind::Draw(_) => {}
        }
        walk_component(self, comp);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use mosaic_ir::builder::{Builder, block, convert, make, string};
    use mosaic_ir::{CompId, TypeTable, View};

    use super::*;
    use crate::testing::TestFolder;
    use crate::workspace::Workspace;

    /// A program that shows one text.
    fn showing(b: &mut Builder, text: Expr) -> CompId {
        let comp = b.component("Main");
        b.state(comp, "text", text);
        comp
    }

    /// What a program shows that calls a function of the library with a text.
    fn calling(name: &str, text: &str, languages: &[&str]) -> Shown {
        let mut b = Builder::new();
        let func = b.intrinsic(name, &[("text", TypeTable::STR)], TypeTable::STR);
        let call = b.code(|b| b.call(func, vec![string(text)])).expr;
        showing(&mut b, call);
        b.program.languages = languages.iter().map(|tag| (*tag).into()).collect();
        Shown::of(&b.finish())
    }

    fn text(letters: &Letters) -> String {
        letters.iter().collect()
    }

    /// Types of the library in which there is no text.
    const WITHOUT_TEXT: &[&str] = &[
        "Bytes",
        "Color",
        "Duration",
        "Instant",
        "List",
        "Map",
        "MessageAnswer",
        "NotAwake",
        "Ratio",
        "Rect",
        "Result",
        "Scheduled",
        "Set",
        "ShareResult",
        "Size",
        "Spoken",
        "StorageProblem",
        "TextSize",
        "Theme",
        "bool",
        "deg",
        "float",
        "float32",
        "image",
        "int",
        "int16",
        "int64",
        "int8",
        "never",
        "px",
        "uint16",
        "uint32",
        "uint64",
        "uint8",
        "void",
    ];

    /// Every function that the library has from the runtime gives something without text, or [`gives`] says which letters.
    ///
    /// If this fails for a new one: say it there, and `Gives::Any` is always right.
    #[test]
    fn every_function_of_the_library_is_known() {
        let core = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../std/core");
        let mut found = 0;
        let mut unknown = Vec::new();
        for entry in std::fs::read_dir(core).expect("the library") {
            let path = entry.expect("a file").path();
            let source = std::fs::read_to_string(&path).expect("a text");
            // The checker puts what a file has in the place of these, and the compiler a constant in that of the last two.
            let is_read_before = |name: &str| {
                path.ends_with("asset.mos") && matches!(name, "bytes" | "names" | "text" | "value")
                    || name == mosaic_ir::shape::SHAPE_OF
                    || name == mosaic_ir::json::FIELD_NAMES
            };
            let mut owner = String::new();
            let mut at = 0;
            for line in source.split_inclusive('\n') {
                let start = at;
                at += line.len();
                if line.trim_end() == "}" {
                    owner.clear();
                }
                let declaration = line.strip_prefix("export ").unwrap_or(line);
                let mut words = ["extend", "service ", "struct "].into_iter();
                if let Some(rest) = words.find_map(|word| declaration.strip_prefix(word)) {
                    let generic = rest
                        .strip_prefix('<')
                        .and_then(|rest| rest.split_once("> "));
                    let rest = generic.map_or(rest, |(_, rest)| rest).trim_start();
                    owner = name_at(rest) + ".";
                }
                let Some(place) = line.find("intrinsic ") else {
                    continue;
                };
                let rest = &source[start + place + "intrinsic ".len()..];
                let (rest, is_func) = match rest.strip_prefix("func ") {
                    Some(rest) => (rest, true),
                    None => match rest.strip_prefix("computed ") {
                        Some(rest) => (rest, false),
                        None => continue,
                    },
                };
                let name = format!("{owner}{}", name_at(rest));
                // Nothing in a finished program can call these.
                let of_tests = ["TestView.", "Found.", "TestClock.", "TestRandom."];
                if of_tests.contains(&&*owner) || is_read_before(&name) {
                    continue;
                }
                found += 1;
                let line = if is_func { after_params(rest) } else { rest };
                let line = line.lines().next().unwrap_or_default();
                let result = line.split_once(if is_func { "->" } else { ":" });
                let result = result.map_or("", |(_, result)| result);
                // Lanes are only of numbers.
                let is_plain = |word: &str| word.is_empty() || WITHOUT_TEXT.contains(&word);
                let mut words = result.split(|c: char| !c.is_alphanumeric());
                if owner != "Lanes." && !words.all(is_plain) && gives(&normalized(&name)).is_none()
                {
                    unknown.push(format!("{name} -> {}", result.trim()));
                }
            }
        }
        assert!(found > 200, "only {found} found");
        assert!(unknown.is_empty(), "{unknown:#?}");
    }

    fn name_at(text: &str) -> String {
        let is_part = |c: &char| c.is_alphanumeric() || *c == '_';
        text.chars().take_while(is_part).collect()
    }

    /// What follows the parameters.
    fn after_params(text: &str) -> &str {
        let mut open = 0;
        for (at, c) in text.char_indices() {
            match c {
                '(' => open += 1,
                ')' if open == 1 => return &text[at + 1..],
                ')' => open -= 1,
                _ => {}
            }
        }
        ""
    }

    #[test]
    fn constants_and_numbers() {
        let mut b = Builder::new();
        showing(&mut b, string("öko"));
        let shown = Shown::of(&b.finish());
        assert_eq!(shown.only().map(text).as_deref(), Some("koö"));
        assert_eq!(shown.families, Some(BTreeSet::new()));

        let mut b = Builder::new();
        let number = make(ExprKind::Const(Const::Float(2.0)), TypeTable::FLOAT);
        showing(
            &mut b,
            convert(Conversion::ToString, number, TypeTable::STR),
        );
        let letters = letters(&b.finish()).expect("they are known");
        assert!("0123456789-.e+NaNInfinity".chars().all(|c| letters.has(c)));
        assert!(!letters.has('z'));
    }

    #[test]
    fn upper_and_lower_case() {
        let letters = |name: &str, of: &str| text(&calling(name, of, &["en"]).letters);
        assert_eq!(letters("string.upper", "straße"), "AERSTaerstß");
        assert_eq!(letters("string.lower", "ΣΑ"), "ΑΣαςσ");
        assert_eq!(letters("string.trim", "Ab"), "Ab");
    }

    #[test]
    fn what_the_library_writes() {
        let months = calling("month_text", "", &["de", "ar-EG"]);
        assert_eq!(months.others, None);
        for c in "März Dezember يناير ديسمبر 0123456789 ٠١٢٣٤٥٦٧٨٩".chars() {
            assert!(months.letters.has(c), "{c}");
        }
        let german = calling("month_text", "", &["de"]).letters;
        assert!(german.has('ä') && !german.has('ي') && !german.has('٣'));
        // Every language, with everything that there is about it: only the letters of its table, and few others.
        for language in data::languages() {
            let shown = calling("number_text", "", &[language]);
            assert!(
                shown.others.is_none() && shown.letters.has('0'),
                "{language}"
            );
        }
    }

    #[test]
    fn what_comes_from_outside() {
        for name in [
            "clipboard.read_text",
            "storage.get",
            "char.from_code",
            "string.sing",
        ] {
            let shown = calling(name, "a", &["en"]);
            assert!(shown.only().is_none(), "{name}");
            assert_eq!(shown.others, Some(format!("`{name}` can give any text")));
            // What the program says itself is known all the same.
            assert!(shown.letters.has('a'));
        }
        let mut b = Builder::new();
        let comp = showing(&mut b, string("a"));
        let input = Node {
            kind: NodeKind::TextInput,
            comp: None,
            attrs: Vec::new(),
            rules: Vec::new(),
            handlers: Vec::new(),
            gestures: Vec::new(),
            is_root: true,
            children: Vec::new(),
            span: mosaic_base::Span::default(),
        };
        b.view(comp, BlockId(0), View::Node(Box::new(input)));
        let shown = Shown::of(&b.finish());
        assert_eq!(shown.others.as_deref(), Some("people can type text"));
    }

    #[test]
    fn a_type_that_gives_itself() {
        let mut b = Builder::new();
        let node = b.strukt("Node", &[], &[]);
        let ty = b.struct_ty(node);
        let next = b.func_ty(&[], ty);
        let field = |ty| mosaic_ir::Field {
            name: "next".into(),
            ty,
            default: None,
            has_other_default: false,
            is_private: false,
        };
        b.program.structs[node].fields.push(field(next));
        let func = b.intrinsic("http.nodes", &[], ty);
        let call = b.code(|b| b.call(func, Vec::new())).expr;
        showing(&mut b, call);
        let mut program = b.finish();
        assert_eq!(Shown::of(&program).others, None);
        program.structs[node].fields.push(field(TypeTable::STR));
        let why = "`http.nodes` can give any text";
        assert_eq!(Shown::of(&program).others.as_deref(), Some(why));
    }

    #[test]
    fn families_that_are_asked_for() {
        let families = |of: &dyn Fn(&mut Builder) -> Expr| {
            let mut b = Builder::new();
            let fields = [("family", TypeTable::STR), ("size", TypeTable::FLOAT)];
            let font = b.strukt("Font", &[], &fields);
            b.program.lang.structs.push(("Font".into(), font));
            let ty = b.struct_ty(font);
            let size = make(ExprKind::Const(Const::Float(16.0)), TypeTable::FLOAT);
            let family = of(&mut b);
            showing(&mut b, make(ExprKind::Struct(vec![family, size]), ty));
            Shown::of(&b.finish())
        };
        let one = families(&|_| string("Lato"));
        assert_eq!(one.families, Some(BTreeSet::from(["Lato".to_owned()])));
        // Its name isn't shown.
        assert!(one.letters.is_empty());
        let computed = families(&|b| {
            let func = b.intrinsic("string.trim", &[("text", TypeTable::STR)], TypeTable::STR);
            b.code(|b| b.call(func, vec![string("Lato")])).expr
        });
        assert_eq!(computed.families, None);
        let inside = families(&|_| block(Vec::new(), string("Lato")));
        assert_eq!(inside.families, one.families);
    }

    #[test]
    fn letters_of_languages() {
        let german = usual(&["de"]);
        assert!("aZäÖßẞ0?–“".chars().all(|c| german.has(c)));
        assert!(!german.has('я') && usual(&["ru"]).has('Я'));
        assert_eq!(usual(&["nothing"]), usual(&["en"]));
    }

    // From source, through the checker.

    fn of_source(source: &str) -> Shown {
        use mosaic_ir::Optimize;
        use mosaic_ir::mono::{MonoOptions, mono_with};
        use mosaic_ir::opt::{OptOptions, opt};

        let folder = TestFolder::package(source);
        let workspace = Workspace::open(folder.path()).expect("a package");
        let mut checked = mosaic_check::check(workspace.project());
        let wrong = checked.diagnostics.iter().filter(|d| d.is_error());
        let wrong: Vec<_> = wrong.map(|d| &d.message).collect();
        assert!(wrong.is_empty(), "{wrong:?}");
        mosaic_check::start(workspace.project(), &mut checked).expect("a program");
        let only = MonoOptions {
            target: Some("web".into()),
            ..MonoOptions::app()
        };
        let program = mono_with(checked.program, &only).expect("a program");
        Shown::of(&opt(program, &OptOptions::release(Optimize::Balanced)))
    }

    #[test]
    fn whole_programs() {
        const APP: &str = "app Small { window Main { Home() } }\n";
        let of_source = |source: &str| of_source(&[APP, source].concat());
        let shown = of_source("component Home { Text(\"öko\") }\n");
        assert_eq!(shown.others, None);
        assert!(
            shown.letters.has('ö') && !shown.letters.has('ß'),
            "{shown:?}"
        );
        let shown = of_source(
            "component Home {\n  state text = \"\"\n  Column {\n    TextInput(label: \"Name\", value: bind text)\n    Text(text)\n  }\n}\n",
        );
        assert_eq!(shown.others.as_deref(), Some("people can type text"));
        // A button hears keys too, but nothing of their text is shown.
        let shown = of_source(
            "component Home {\n  state count = 0\n  Button(\"Add $count\", on click => count += 1)\n}\nimport std.ui.{Button}\n",
        );
        assert_eq!(shown.others, None);
        assert!("Add 0123456789".chars().all(|c| shown.letters.has(c)));
    }
}
