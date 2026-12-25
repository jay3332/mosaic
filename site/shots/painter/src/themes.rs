//! Themes, whose values the checker doesn't lower yet: it only knows the type of every token.
//!
//! So a component is written for each theme, with a `computed` for every value, word for word as it stands in the theme, beside copies of
//! the private functions of the theme. The checker lowers it, and the code of each `computed` moves into [`mosaic_ir::Theme::values`], which is
//! where it belongs. The interpreter evaluates it, light or dark. No value is written down in this program.
//!
//! The name of a theme can also be a value, as in `property look: Theme = Midnight`. The checker has no meaning for that either, so it is
//! replaced by a call with the number of the theme, and that call by the number itself after the checker.

use std::collections::HashMap;
use std::fmt::Write;

use mosaic_base::{FileId, IndexVec, Span};
use mosaic_check::Project;
use mosaic_ir::visit::VisitorMut;
use mosaic_ir::visit::write::walk_expr;
use mosaic_ir::{CellKind, Const, Expr, ExprKind, FuncId, Program, Theme, ThemeId, TokenId};
use mosaic_syntax::ast::{ItemKind, ThemeEntry};

use crate::source::{self, Edit};
use crate::{Result, wrong};

/// The function that stands for a theme until the checker is done.
const NUMBERED: &str = "shot_theme";

/// Texts that go to the end of a file, and new files with their names.
type Added = (HashMap<FileId, String>, Vec<(String, String)>);

/// What is added to a file of the library, so that the name of a theme can be a value.
pub const LIBRARY: &str = "\n/// Stands for the theme with this number.\nexport intrinsic func shot_theme(number: int) -> Theme\n";

/// A theme as it is written.
struct Written {
    name: String,
    base: Option<String>,
    file: FileId,
    is_std: bool,
    /// Group, token and the text of its value.
    values: Vec<(String, String, String)>,
    /// The texts of its functions, by name.
    funcs: Vec<(String, String)>,
}

/// All themes of the library and the program, each one after the one that it extends.
pub struct Themes {
    all: Vec<Written>,
    /// How the type of a token is written where it is declared, by `group.token`.
    types: HashMap<String, String>,
}

impl Themes {
    pub fn read(project: &Project) -> Result<Self> {
        let mut found = Vec::new();
        let mut types = HashMap::new();
        for file in project.files() {
            for item in &project.parsed(file).module.items {
                let ItemKind::Theme(theme) = &item.kind else {
                    continue;
                };
                let text = |span| project.sources().slice(span).to_owned();
                let name = theme.name.name.to_string();
                let base = theme.base.as_ref().and_then(|path| path.parts.last());
                let base = base.map(|part| part.name.to_string());
                let mut made = Written {
                    base: base.or_else(|| (name != "Base").then(|| "Base".to_owned())),
                    name,
                    file,
                    is_std: project.is_std(file),
                    values: Vec::new(),
                    funcs: Vec::new(),
                };
                for entry in &theme.entries {
                    match entry {
                        ThemeEntry::Group(group, tokens) => {
                            for token in tokens {
                                let ThemeEntry::Token(token) = token else {
                                    return wrong("groups of tokens don't nest");
                                };
                                let (group, name) =
                                    (group.name.to_string(), token.name.name.to_string());
                                if let Some(ty) = &token.ty {
                                    types.insert(format!("{group}.{name}"), text(ty.span));
                                }
                                made.values.push((group, name, text(token.value.span)));
                            }
                        }
                        ThemeEntry::Func(func) => made
                            .funcs
                            .push((func.name.name.to_string(), text(func.span))),
                        ThemeEntry::Token(token) => {
                            return wrong(format!(
                                "the token {} stands in no group",
                                token.name.name
                            ));
                        }
                        ThemeEntry::Use(..) => {
                            return wrong(format!(
                                "`use … for …` in the theme {} can't be shown yet",
                                made.name
                            ));
                        }
                    }
                }
                found.push(made);
            }
        }
        // The values of a theme start with those of the one that it extends.
        let mut all: Vec<Written> = Vec::new();
        while !found.is_empty() {
            let is_ready = |theme: &Written| {
                theme
                    .base
                    .as_ref()
                    .is_none_or(|base| all.iter().any(|t| t.name == *base))
            };
            let Some(at) = found.iter().position(is_ready) else {
                return wrong(format!(
                    "the theme {} extends one that doesn't exist, or itself",
                    found[0].name
                ));
            };
            all.push(found.remove(at));
        }
        Ok(Self { all, types })
    }

    /// The number of a theme.
    pub fn number(&self, name: &str) -> Result<ThemeId> {
        match self.all.iter().position(|theme| theme.name == name) {
            Some(at) => Ok(ThemeId(at as u32)),
            None => {
                let names: Vec<_> = self.all.iter().map(|theme| theme.name.as_str()).collect();
                wrong(format!(
                    "there is no theme {name}. There are: {}",
                    names.join(", ")
                ))
            }
        }
    }

    /// What has to be added to the files of the program, and new files: a component for each theme.
    pub fn components(&self) -> Result<Added> {
        let (mut added, mut files) = (HashMap::new(), Vec::new());
        for (n, theme) in self.all.iter().enumerate() {
            // Its own functions and those of the themes that it extends, of which the nearest count.
            let mut funcs: Vec<(&str, &str)> = Vec::new();
            let mut next = Some(theme);
            while let Some(theme) = next {
                for (name, text) in &theme.funcs {
                    if !funcs.iter().any(|(known, _)| known == name) {
                        funcs.push((name, text));
                    }
                }
                next = theme
                    .base
                    .as_deref()
                    .and_then(|base| self.all.iter().find(|t| t.name == base));
            }
            // Several themes can stand in one file, and each has functions of its own.
            let names: Vec<&str> = funcs.iter().map(|(name, _)| *name).collect();
            let own = |text: &str| {
                source::renamed(text, |name| {
                    names.contains(&name).then(|| format!("shot_{n}_{name}"))
                })
            };
            let mut text = String::new();
            for (_, func) in &funcs {
                writeln!(text, "{}", own(func)).unwrap();
            }
            writeln!(text, "component ShotTheme{n} {{").unwrap();
            for (group, token, value) in &theme.values {
                let Some(ty) = self.types.get(&format!("{group}.{token}")) else {
                    return wrong(format!(
                        "the token {group}.{token} has no type where it is declared, so it can't be shown yet"
                    ));
                };
                writeln!(text, "  computed {group}__{token}: {ty} = {}", own(value)).unwrap();
            }
            writeln!(text, "  Box()\n}}").unwrap();
            if theme.is_std {
                files.push((format!("shot_theme_{n}.mos"), text));
            } else {
                // It can use what is in the same file.
                added
                    .entry(theme.file)
                    .or_insert_with(|| String::from("\n"))
                    .push_str(&text);
            }
        }
        Ok((added, files))
    }

    /// Replaces the names of themes that stand for a value.
    pub fn as_values(&self, project: &Project, file: FileId) -> Option<String> {
        let text = &project.sources().file(file).text;
        // Where such a name isn't a value.
        let mut others: Vec<Span> = Vec::new();
        for item in &project.parsed(file).module.items {
            match &item.kind {
                ItemKind::Theme(theme) => {
                    others.push(theme.name.span);
                    others.extend(
                        theme
                            .base
                            .iter()
                            .flat_map(|path| &path.parts)
                            .map(|part| part.span),
                    );
                }
                ItemKind::Import(_) | ItemKind::App(_) => others.push(item.span),
                _ => {}
            }
        }
        let tokens = source::Tokens::of(file, text);
        let mut edits = Vec::new();
        for i in 0..tokens.len() {
            let Some(n) = self
                .all
                .iter()
                .position(|theme| theme.name == tokens.word(i))
            else {
                continue;
            };
            let span = tokens.span(i);
            let is_value = !others
                .iter()
                .any(|other| other.start <= span.start && span.end <= other.end);
            if is_value && tokens.word(i + 1) != "(" && (i == 0 || tokens.word(i - 1) != ".") {
                edits.push(Edit::replace(span, format!("{NUMBERED}({n})")));
            }
        }
        (!edits.is_empty()).then(|| source::edited(text, edits))
    }

    /// Takes the values out of the lowered components, and gives them to the program.
    pub fn settle(&self, program: &mut Program) -> Result<()> {
        let mut all: Vec<Vec<Option<Expr>>> = Vec::new();
        for (n, written) in self.all.iter().enumerate() {
            let name = format!("ShotTheme{n}");
            let comp = program
                .comps
                .iter()
                .find(|comp| comp.name.as_str() == name)
                .expect("it was just written");
            let mut values = match &written.base {
                Some(base) => all[self.number(base)?.0 as usize].clone(),
                None => vec![None; program.tokens.len()],
            };
            for cell in &comp.cells {
                let CellKind::Computed(code) = &cell.kind else {
                    continue;
                };
                let Some((group, token)) = cell.name.as_str().split_once("__") else {
                    continue;
                };
                if !code.locals.is_empty() {
                    return wrong(format!(
                        "the value of {group}.{token} in {} has variables, which can't be shown yet",
                        written.name
                    ));
                }
                let name = format!("{group}.{token}");
                let Some(at) = program
                    .tokens
                    .iter()
                    .position(|token| token.name.as_str() == name)
                else {
                    return wrong(format!("there is no token {name}"));
                };
                values[at] = Some(code.expr.clone());
            }
            all.push(values);
        }
        for (values, written) in all.iter().zip(&self.all) {
            let mut own = IndexVec::<TokenId, Expr>::new();
            for (at, value) in values.iter().enumerate() {
                // A token that only another theme has can't be meant here, but every theme needs a value for each.
                let value = value
                    .as_ref()
                    .or_else(|| all.iter().find_map(|values| values[at].as_ref()));
                own.push(
                    value
                        .expect("a token has a value where it is declared")
                        .clone(),
                );
            }
            let spans = own.iter().map(|value| value.span).collect();
            program.themes.push(Theme {
                name: written.name.as_str().into(),
                values: own,
                spans,
                span: Span::default(),
            });
        }
        let Some(func) = program
            .funcs
            .iter_enumerated()
            .find(|(_, func)| func.name.as_str() == NUMBERED)
        else {
            return Ok(());
        };
        let mut numbers = Numbers { func: func.0 };
        mosaic_ir::visit::write::walk_program(&mut numbers, program);
        Ok(())
    }
}

/// Puts the number of a theme in the place of the calls that stand for it.
struct Numbers {
    func: FuncId,
}

impl VisitorMut for Numbers {
    fn expr(&mut self, e: &mut Expr) {
        if let ExprKind::Call(func, _, args) = &e.kind
            && *func == self.func
            && let Some(ExprKind::Const(Const::Int(number))) = args.first().map(|arg| &arg.kind)
        {
            e.kind = ExprKind::Const(Const::Int(*number));
            return;
        }
        walk_expr(self, e);
    }
}
