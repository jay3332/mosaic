//! `markdown.files<Post>("posts", at: name => "/blog/$name")`: a folder of texts, each with a head that is read into a type.
//!
//! The checker makes a constant with what only it knows: what is in the folder, the heads as values with their mistakes at their places, and the
//! pictures that come with the program. It also looks whether links to other texts lead to a file. The function `made` of `markdown.mos` makes titles,
//! addresses and links out of it, like any other code.

use std::ops::Range;

use mosaic_base::{Diagnostic, FileId, Severity, Span, Symbol};
use mosaic_ir::json::{JsonForm, JsonForms};
use mosaic_ir::{Expr, ExprKind, FuncId, Ty, TyId, TypeTable};
use mosaic_syntax::ast::{self, ArgKind};

use super::Body;
use super::asset::constant;
use super::infer::{Called, Given};
use crate::assets::data::{self, Data, Format, Kind};
use crate::assets::markdown::{self, Address};
use crate::assets::{Wanted, Written, head, path_in};
use crate::checker::Mention;
use crate::tags::Tag;

/// The name of the field, and in heads, that `File.title` is taken from.
const TITLE: &str = "title";

/// How many pictures and texts are looked for that aren't there. Each search goes through the package.
const MOST_MISSING: usize = 20;

/// The argument that says where the files are.
pub(super) fn path_argument(args: &[ast::Arg]) -> Option<&ast::Expr> {
    let values = args.iter().filter_map(|arg| match &arg.kind {
        ArgKind::Value { name, value, .. } => Some((name, value)),
        _ => None,
    });
    let mut paths = values.filter(|(name, _)| {
        name.as_ref()
            .is_none_or(|name| matches!(name.name.as_str(), "path" | "folder"))
    });
    paths.next().map(|(_, value)| value)
}

/// How many texts of a folder are named that have HTML in them.
const MOST_WITH_HTML: usize = 20;

/// What is wrong with the pictures and links in the texts of a folder.
#[derive(Default)]
struct Missing {
    problems: Vec<Diagnostic>,
    /// How many more there are.
    more: usize,
    /// How many texts have HTML in them.
    with_html: usize,
}

impl<'a> Body<'_, 'a> {
    /// A call of `markdown.files`.
    pub(super) fn text_files(&mut self, func: FuncId, called: Called, given: Given<'a>) -> Expr {
        let (ret, span) = (called.ret, given.span);
        let wrong = Expr::new(ExprKind::Error, ret, span);
        let lang = &self.c.lang;
        let (Some(found), Some(made)) = (lang.markdown_found, lang.markdown_made) else {
            return wrong;
        };
        debug_assert_eq!(lang.markdown_files, Some(func));
        let mut values = called.values.into_iter();
        let (Some(folder), Some(at)) = (values.next(), values.next()) else {
            return wrong;
        };
        let sources = self.c.program.funcs[found].ret;
        let sources = self.c.subst(sources, &called.type_args, None);
        let read = Called {
            values: vec![folder],
            type_args: called.type_args.clone(),
            ret: sources,
            given: vec![true],
            before: Vec::new(),
            lent: Vec::new(),
        };
        let files = self.asset(found, Wanted::Texts, read, given);
        self.mention(Mention::Func(made), given.name);
        let call = ExprKind::Call(made, called.type_args, vec![files, at]);
        super::call::after(called.before, Expr::new(call, ret, span))
    }

    /// All texts of a folder as a constant list of the type `ty`, which `markdown.mos` calls `List<Source<T>>`. Nothing if something is wrong,
    /// which is reported. `call` is what asks for them in the program.
    pub(super) fn texts_in(&mut self, folder: Written<'_>, ty: TyId, call: Span) -> Option<Expr> {
        let Ty::List(item) = *self.c.kind(ty) else {
            return None;
        };
        let Ty::Struct(_, args) = self.c.kind(item).clone() else {
            return None;
        };
        let head = *args.first()?;
        if !self.can_be_in_a_file(head, call) {
            return None;
        }
        if !self.can_be_a_table(head) {
            let shown = self.show(head);
            let message = format!("the head of a text is a group of names, and never a `{shown}`");
            let error = Diagnostic::error("asset.type", call, message);
            self.report(error.note("read it as a struct, with a field for each name"));
            return None;
        }
        let names = match folder.read_names() {
            Ok(names) => names.into_iter(),
            Err(problem) => {
                self.report(*problem);
                return None;
            }
        };
        let names = names.filter_map(|file| {
            let (name, ending) = file.as_str().rsplit_once('.')?;
            let is_text = ending.eq_ignore_ascii_case("md");
            (is_text && !name.is_empty() && !name.ends_with('/')).then_some((file, name))
        });
        let names: Vec<(Symbol, &str)> = names.collect();
        if names.is_empty() {
            let message = format!("`{}` has no file that ends with `.md`", folder.path);
            let warning = Diagnostic::warning("asset.missing", folder.literal, message);
            self.report(warning.note("so this list is empty"));
        }
        let mut missing = Missing::default();
        let mut is_right = true;
        let mut all = Vec::with_capacity(names.len());
        for (file, name) in names {
            let path = format!("{}/{file}", folder.path);
            let file = Written {
                path: &path,
                wanted: Wanted::Text,
                ..folder
            };
            let source = self.source(file, name, head, item, call, &mut missing);
            is_right &= source.is_some();
            all.extend(source);
        }
        if missing.more > 0
            && let Some(last) = missing.problems.last_mut()
        {
            let more = missing.more;
            last.notes.push(match more {
                1 => "there is one more file that is missing".into(),
                _ => format!("there are {more} more files that are missing"),
            });
        }
        for problem in missing.problems {
            self.report(problem.label(call, "this text is read here"));
        }
        is_right.then(|| Expr::new(ExprKind::List(all), ty, call))
    }

    /// One text, as a `Source` of `markdown.mos`, which is the type `ty`.
    fn source(
        &mut self,
        file: Written<'_>,
        name: &str,
        head: TyId,
        ty: TyId,
        call: Span,
        missing: &mut Missing,
    ) -> Option<Expr> {
        self.depends_on(file);
        let id = match file.read_data() {
            Ok(id) => id,
            Err(problem) => {
                self.report(*problem);
                return None;
            }
        };
        let project = self.c.project;
        let whole = &project.sources().file(id).text;
        // All of it, for what is wrong with the pictures and links.
        let split = head::split(whole);
        let text = &whole[split.text..];
        let start = split.text + markdown::empty_lines(text);
        let pictures = self.pictures_of(file, id, start, &whole[start..], missing);
        self.others_in(id, start, &whole[start..], call, missing);
        let text = &whole[start..];
        let mut data = match data::read(Format::Head, id, whole) {
            Ok(data) => data,
            Err(problems) => {
                self.report_content(problems, 0, head, call);
                return None;
            }
        };
        let title = self.title_of(&mut data, head, call);
        let head = self.read_content(file, Format::Head, &data, head, call);
        let (title, head) = (title.ok()?, head?);
        let (heading, text) = text.split_at(markdown::after_heading(text));
        let types = self.c.parts_of(ty);
        let [_, _, optional, _, _, texts, addresses] = types[..] else {
            return None;
        };
        let title = match title {
            Some(title) => ExprKind::Some(Box::new(constant(Symbol::new(&title), call))),
            None => ExprKind::None,
        };
        let text = markdown::parts(text, !pictures.is_empty())
            .into_iter()
            .map(|part| constant(Symbol::new(part), call))
            .collect();
        let parts = vec![
            constant(Symbol::new(file.path), call),
            constant(Symbol::new(name), call),
            Expr::new(title, optional, call),
            head,
            constant(Symbol::new(heading), call),
            Expr::new(ExprKind::List(text), texts, call),
            Expr::new(ExprKind::Map(pictures), addresses, call),
        ];
        Some(Expr::new(ExprKind::Struct(parts), ty, call))
    }

    /// The title in a head. It is taken out if the type has no field for it, because nobody has to declare one.
    fn title_of(
        &mut self,
        head: &mut Data<'_>,
        ty: TyId,
        call: Span,
    ) -> Result<Option<String>, ()> {
        let Kind::Object(entries) = &mut head.kind else {
            return Ok(None);
        };
        let Some(at) = entries.iter().position(|entry| entry.name == TITLE) else {
            return Ok(None);
        };
        let is_left = self.has_field(ty, TITLE);
        let title = match &entries[at].value.kind {
            Kind::Text(text) | Kind::Plain(text) => Ok(Some(text.to_string())),
            Kind::Null => Ok(None),
            _ if is_left => Ok(None),
            _ => {
                let message = "`title` has to be a text";
                let problem = Diagnostic::error("asset.content", entries[at].span, message);
                self.report_content(vec![problem], 0, ty, call);
                Err(())
            }
        };
        if !is_left {
            entries.remove(at);
        }
        title.map(|title| title.filter(|title| !title.trim().is_empty()))
    }

    /// Whether a value of this type can have something with a name. Only a struct says which names it has.
    fn has_field(&self, ty: TyId, name: &str) -> bool {
        match self.c.kind(ty) {
            Ty::Optional(inner) => self.has_field(*inner, name),
            Ty::Refined(id) => self.has_field(self.c.program.refined[*id].base, name),
            Ty::Struct(id, _) => {
                let forms = JsonForms::of(&self.c.program);
                let form = forms.form(self.c.kind(ty));
                let mut fields = self.c.program.structs[*id].fields.iter();
                let has_rest = forms.rest_of(&self.c.program, *id).is_some();
                form != JsonForm::Parts
                    || has_rest
                    || fields.any(|field| field.name.as_str() == name)
            }
            _ => true,
        }
    }

    /// The addresses of the pictures in a text that come with the program: how the text writes each, and what stands there in the program.
    /// Warns about links to texts that aren't there.
    fn pictures_of(
        &mut self,
        file: Written<'_>,
        id: FileId,
        start: usize,
        text: &str,
        missing: &mut Missing,
    ) -> Vec<(Expr, Expr)> {
        let Some(address_of) = self.c.lang.asset_address else {
            return Vec::new();
        };
        let mut known: Vec<String> = Vec::new();
        let mut found = Vec::new();
        for Address {
            place,
            is_link,
            text,
        } in markdown::addresses(text)
        {
            let Some(path) = markdown::path_of(&text) else {
                continue;
            };
            if known.contains(&text) {
                continue;
            }
            let at = |at: usize| (start + at) as u32;
            let place = Span::new(id, at(place.start), at(place.end));
            // Nobody knows here what is around the package.
            if is_link && self.leads_out(file, &path) {
                continue;
            }
            if missing.problems.len() >= MOST_MISSING && !self.is_there(file, &path) {
                missing.more += 1;
                continue;
            }
            if is_link {
                missing.problems.extend(self.wrong_link(file, &path, place));
                known.push(text);
                continue;
            }
            match self.packed(file, &path, place) {
                Ok(name) => {
                    let name = constant(name, place);
                    let call = ExprKind::Call(address_of, Vec::new(), vec![name]);
                    let call = Expr::new(call, TypeTable::STR, place);
                    found.push((constant(Symbol::new(&text), place), call));
                    self.c.opener.has_addresses = true;
                }
                Err(problem) => missing.problems.push(as_warning(*problem)),
            }
            known.push(text);
        }
        found
    }

    /// Warns about HTML in a text, once, and keeps its tags for [`crate::checker::Checker::unknown_tags`].
    fn others_in(
        &mut self,
        id: FileId,
        start: usize,
        text: &str,
        call: Span,
        missing: &mut Missing,
    ) {
        let markdown::Others { tags, html } = markdown::others(text);
        let at = |place: &Range<usize>| {
            let [first, last] = [place.start, place.end].map(|at| (start + at) as u32);
            Span::new(id, first, last)
        };
        for place in &tags {
            let name = text[place.clone()].to_owned();
            let place = at(place);
            self.c.tags.push(Tag { name, place, call });
        }
        let Some(first) = html.first() else {
            return;
        };
        missing.with_html += 1;
        if missing.with_html > MOST_WITH_HTML {
            return;
        }
        let message = "HTML in Markdown is shown as text";
        let mut warning = Diagnostic::warning("markdown.html", at(first), message)
            .label(call, "this text is read here")
            .note("a tag, `::name{…}`, can be any component: `show` of `Markdown` says which");
        match html.len() - 1 {
            0 => {}
            1 => warning = warning.note("there is one more in this text"),
            more => warning = warning.note(format!("there are {more} more in this text")),
        }
        self.report(warning);
    }

    /// What is wrong with a link that leads from a file to another text.
    fn wrong_link(&mut self, file: Written<'_>, path: &str, place: Span) -> Option<Diagnostic> {
        let folder = file.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let path = path_in(folder, 0, path);
        let text = Written {
            path: &path,
            literal: place,
            wanted: Wanted::Text,
            seen_from: Some(folder),
            ..file
        };
        self.depends_on(text);
        text.problem().map(as_warning)
    }

    /// Whether a path that is seen from a file leads out of the package, or out of the folder with a name of its own that the file is in.
    fn leads_out(&self, file: Written<'_>, path: &str) -> bool {
        let folder = file.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let least = usize::from(self.c.project.elsewhere(file.package, folder).is_some());
        let mut parts = path_in(folder, least, path);
        parts.push('/');
        parts.starts_with("../") || parts.contains("/../")
    }

    /// Whether a file has another one beside it.
    fn is_there(&self, file: Written<'_>, path: &str) -> bool {
        let folder = file.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let path = path_in(folder, 0, path);
        self.c.project.has_file(file.package, &path)
    }
}

/// A file that isn't there is no reason to build nothing: the text can be read without it.
fn as_warning(mut problem: Diagnostic) -> Diagnostic {
    problem.severity = Severity::Warning;
    for fix in &mut problem.fixes {
        for edit in &mut fix.edits {
            edit.text = markdown::written_path(edit.text.trim_matches('"'));
        }
    }
    problem
}
