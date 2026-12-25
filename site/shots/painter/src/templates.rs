//! `use Primary`, which the checker doesn't lower yet (`Body::template` in crates/mosaic_check/src/body/view/style.rs gives nothing).
//!
//! 1. Before the checker, each `use T` in a call becomes a rule with what the template says, word for word:
//!    `when window.width < 1000001px { set background = color.accent … when hovered { … } }`. The condition always holds, and its number says
//!    which template it was. So the checker lowers values, shorthands and conditions as it does everywhere. The parameters of a template are
//!    replaced by what the call gives for them.
//! 2. After it, these rules move to where templates belong: below the arguments and rules of the call, later templates over earlier ones. This
//!    follows "Precedence" in chapter 10 of the specification and `Sheet::over` in the checker.
//!
//! Not supported, with a message: `use` in a `when`. A gesture, which is used in the same way, does nothing.

use mosaic_abi::Interaction;
use mosaic_base::{FileId, Span};
use mosaic_check::Project;
use mosaic_ir::visit::VisitorMut;
use mosaic_ir::visit::write::{walk_comp_use, walk_component, walk_node};
use mosaic_ir::{Attr, BlockId, CompUse, Node, Program, Rule, StyleCond, Ty, TypeTable};
use mosaic_syntax::ast::{self, Arg, ArgKind, ItemKind, MemberKind, Style, StyleKind, TypeKind};

use crate::source::{self, Edit, Tokens};
use crate::{Result, wrong};

/// Widths from here on are marks. No window is as wide.
const FIRST: f64 = 1_000_001.0;
/// Widths from here on stand for `hovered`, `pressed` and so on of a template, where the program that uses it has something else of that name.
const FACTS: f64 = 2_000_001.0;

struct Template {
    name: String,
    /// The component, or `View`.
    of: String,
    /// Names of the parameters, with what they are if nothing is given.
    params: Vec<Param>,
    /// Templates that it uses with what it gives them, and its rules.
    uses: Vec<(String, Vec<Given>)>,
    rules: Vec<Said>,
}

/// A name and what it is if nothing is given.
type Param = (String, Option<String>);

/// An argument for a template: its label, if it has one, and its value.
type Given = (Option<String>, String);

enum Said {
    Set(String, String),
    When(String, Vec<Said>),
}

/// The templates of the library and the program.
pub struct Templates {
    all: Vec<Template>,
    gestures: Vec<String>,
    /// The properties of each component, with what they are if nothing is given.
    props: Vec<(String, Vec<Param>)>,
    marks: usize,
    /// Names of states that the program has for something else. See [`taken`].
    taken: Vec<(String, String)>,
}

impl Templates {
    pub fn read(project: &Project) -> Result<Self> {
        let (mut all, mut gestures, mut props) = (Vec::new(), Vec::new(), Vec::new());
        for file in project.files() {
            let text = |span| on_one_line(project, span);
            for item in &project.parsed(file).module.items {
                let template = match &item.kind {
                    ItemKind::Template(template) => template,
                    ItemKind::Gesture(gesture) => {
                        gestures.push(gesture.name.name.to_string());
                        continue;
                    }
                    ItemKind::Component(component) => {
                        let members = component.members.iter();
                        let own = members.filter_map(|member| match &member.kind {
                            MemberKind::Property(property) => Some(param(property, text)),
                            _ => None,
                        });
                        props.push((component.name.name.to_string(), own.collect()));
                        continue;
                    }
                    _ => continue,
                };
                let TypeKind::Named(of, _) = &template.target.kind else {
                    continue;
                };
                let mut uses = Vec::new();
                for style in &template.rules {
                    if let StyleKind::Use(used) = &style.kind {
                        let name = used
                            .name
                            .parts
                            .last()
                            .expect("a path has a part")
                            .name
                            .to_string();
                        uses.push((name, given(used.args.as_deref().unwrap_or(&[]), text)));
                    }
                }
                all.push(Template {
                    name: template.name.name.to_string(),
                    of: of.parts.last().expect("a path has a part").name.to_string(),
                    params: template.params.iter().map(|p| param(p, text)).collect(),
                    uses,
                    rules: read(project, &template.rules, true)?,
                });
            }
        }
        Ok(Self {
            all,
            gestures,
            props,
            taken: Vec::new(),
            marks: 0,
        })
    }

    fn find(&self, name: &str, of: &str) -> Option<&Template> {
        let named = |of: &str| self.all.iter().find(|t| t.name == name && t.of == of);
        named(of).or_else(|| named("View"))
    }

    /// What the properties of a component are in a call with these arguments.
    fn own(&self, of: &str, given: &[Given]) -> Vec<(String, String)> {
        let props = self.props.iter().find(|(name, _)| name == of);
        let props = props.map_or(&[][..], |(_, props)| props).iter();
        let value = |name: &String| {
            let given = given
                .iter()
                .find(|(label, _)| label.as_ref() == Some(name))?;
            Some(given.1.strip_prefix("bind ").unwrap_or(&given.1).to_owned())
        };
        props
            .filter(|(name, _)| Interaction::ALL.iter().all(|fact| fact.name() != name))
            .filter_map(|(name, usual)| {
                Some((name.clone(), value(name).or_else(|| usual.clone())?))
            })
            .collect()
    }

    /// The rules that a template stands for, the weakest first. `call` has the arguments of the call itself.
    fn rules(
        &self,
        name: &str,
        of: &str,
        given: &[Given],
        call: &[Given],
        depth: usize,
        out: &mut Vec<String>,
    ) -> Result<()> {
        let Some(template) = self.find(name, of) else {
            return wrong(format!("there is no template {name} for {of}"));
        };
        if depth > 20 {
            return wrong(format!("the template {name} uses itself"));
        }
        let mut plain = given.iter().filter(|(label, _)| label.is_none());
        let mut values = Vec::new();
        for (param, usual) in &template.params {
            let labelled = given
                .iter()
                .find(|(label, _)| label.as_ref() == Some(param));
            let value = labelled
                .or_else(|| plain.next())
                .map(|(_, value)| value)
                .or(usual.as_ref());
            let Some(value) = value else {
                return wrong(format!("`use {name}` gives nothing for `{param}`"));
            };
            values.push((param.clone(), value.clone()));
        }
        for (used, given) in &template.uses {
            let given: Vec<Given> = given
                .iter()
                .map(|(label, value)| (label.clone(), source::substituted(value, &values)))
                .collect();
            self.rules(used, of, &given, call, depth + 1, out)?;
        }
        let is_param = |name: &str| values.iter().any(|(param, _)| param == name);
        let set: Vec<&str> = call
            .iter()
            .filter_map(|(label, _)| label.as_deref())
            .collect();
        let mut said = Conditions {
            taken: self.taken.clone(),
            own: self.own(of, call),
        };
        said.taken.retain(|(name, _)| !is_param(name));
        said.own.retain(|(name, _)| !is_param(name));
        let said = write(&template.rules, &set, &said);
        out.push(source::substituted(&said, &values));
        Ok(())
    }

    /// Puts what templates say in the place of each `use` in a call.
    pub fn expand(&mut self, file: FileId, text: &str) -> Result<String> {
        let tokens = Tokens::of(file, text);
        self.taken = taken(&tokens);
        let mut edits = Vec::new();
        // Words that open something that isn't closed yet
        let mut open: Vec<usize> = Vec::new();
        for i in 0..tokens.len() {
            match tokens.word(i) {
                "(" | "[" | "{" => open.push(i),
                ")" | "]" | "}" => drop(open.pop()),
                // `use:` is the label of an argument.
                "use"
                    if i > 0
                        && matches!(tokens.word(i - 1), "(" | ",")
                        && tokens.word(i + 1) != ":" =>
                {
                    let Some(&call) = open.last().filter(|&&at| at > 0 && tokens.word(at) == "(")
                    else {
                        continue;
                    };
                    let of = tokens.word(call - 1);
                    let mut end = i + 1;
                    while tokens.word(end + 1) == "." {
                        end += 2;
                    }
                    let name = tokens.word(end);
                    if self.find(name, of).is_none() {
                        if !self.gestures.iter().any(|gesture| gesture == name) {
                            return wrong(format!("there is no template {name} for {of}"));
                        }
                        continue;
                    }
                    let mut given = Vec::new();
                    if tokens.word(end + 1) == "(" {
                        let close = tokens.end_of(end + 1);
                        given = arguments(&tokens, end + 1, close, text);
                        end = close;
                    }
                    // An argument of the call wins over all that a template says.
                    let close = tokens.end_of(call);
                    let call = arguments(&tokens, call, close, text);
                    let mut rules = Vec::new();
                    self.rules(name, of, &given, &call, 0, &mut rules)?;
                    let first = FIRST as usize + self.marks;
                    self.marks += rules.len();
                    let rules = rules.iter().enumerate();
                    let rules: Vec<_> = rules
                        .map(|(n, rule)| {
                            format!("when window.width < {}px {{ {rule} }}", first + n)
                        })
                        .collect();
                    let span = Span::new(file, tokens.span(i).start, tokens.span(end).end);
                    edits.push(Edit::replace(span, rules.join(", ")));
                }
                _ => {}
            }
        }
        Ok(source::edited(text, edits))
    }
}

/// The arguments between two brackets.
fn arguments(tokens: &Tokens<'_>, open: usize, close: usize, text: &str) -> Vec<Given> {
    let mut all = Vec::new();
    let mut at = open + 1;
    while at < close {
        let from = at;
        while at < close && tokens.word(at) != "," {
            at = if matches!(tokens.word(at), "(" | "[" | "{") {
                tokens.end_of(at) + 1
            } else {
                at + 1
            };
        }
        let is_labelled = tokens.word(from + 1) == ":";
        let first = if is_labelled { from + 2 } else { from };
        if first < at {
            let value = &text[tokens.span(first).start as usize..tokens.span(at - 1).end as usize];
            all.push((
                is_labelled.then(|| tokens.word(from).to_owned()),
                value.to_owned(),
            ));
        }
        at += 1;
    }
    all
}

fn given(args: &[Arg], text: impl Fn(Span) -> String) -> Vec<Given> {
    let values = args.iter().filter_map(|arg| match &arg.kind {
        ArgKind::Value { name, value, .. } => {
            Some((name.map(|name| name.name.to_string()), text(value.span)))
        }
        _ => None,
    });
    values.collect()
}

fn param(param: &ast::Param, text: impl Fn(Span) -> String) -> Param {
    let usual = param.default.as_ref().map(|value| text(value.span));
    (param.name.name.to_string(), usual)
}

/// A part of a program without line ends, so that lines keep their numbers where it is put.
fn on_one_line(project: &Project, span: Span) -> String {
    let lines = project.sources().slice(span).lines();
    lines
        .map(|line| line.split(" //").next().unwrap_or("").trim())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The names among `hovered`, `pressed` and so on that a program has for something else, with the conditions that stand for the states.
fn taken(tokens: &Tokens<'_>) -> Vec<(String, String)> {
    let is_declared = |name: &str| {
        let declares = |word| {
            matches!(
                word,
                "func" | "state" | "property" | "computed" | "const" | "let" | "var"
            )
        };
        (1..tokens.len()).any(|i| tokens.word(i) == name && declares(tokens.word(i - 1)))
    };
    let stand_in = |fact: &Interaction| format!("window.width < {}px", FACTS as u64 + *fact as u64);
    let facts = Interaction::ALL
        .iter()
        .filter(|fact| is_declared(fact.name()));
    facts
        .map(|fact| (fact.name().to_string(), stand_in(fact)))
        .collect()
}

/// What has to hold together: `a && (b || c)` are two parts.
fn parts(cond: &str) -> Vec<&str> {
    let (mut depth, mut from, mut out) = (0, 0, Vec::new());
    for (at, c) in cond.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '|' if depth == 0 => return vec![cond],
            '&' if depth == 0 && cond[from..at].ends_with('&') => {
                out.push(cond[from..at - 1].trim());
                from = at + 1;
            }
            _ => {}
        }
    }
    out.push(cond[from..].trim());
    out
}

/// Rules as their text. `use` counts only directly in a template.
fn read(project: &Project, styles: &[Style], is_top: bool) -> Result<Vec<Said>> {
    let text = |span: Span| on_one_line(project, span);
    let mut out = Vec::new();
    for style in styles {
        match &style.kind {
            StyleKind::Set { name, raw, value } => {
                let raw = if *raw { "raw " } else { "" };
                out.push(Said::Set(
                    name.name.to_string(),
                    format!("{raw}{}", text(value.span)),
                ));
            }
            StyleKind::When { cond, rules } => {
                out.push(Said::When(text(cond.span), read(project, rules, false)?));
            }
            StyleKind::Use(_) if is_top => {}
            StyleKind::Use(_) => return wrong("`use` in a `when` can't be shown yet"),
        }
    }
    Ok(out)
}

/// What stands in the conditions of a template for names that mean nothing, or something else, where the text is put.
struct Conditions {
    /// States of the view. Each part of a condition gets a `when` of its own then: the checker makes one piece of code out of a stand-in and
    /// a parameter, and then nobody finds the stand-in again.
    taken: Vec<(String, String)>,
    /// Properties of the component, with their values.
    own: Vec<(String, String)>,
}

/// Rules as text again.
fn write(rules: &[Said], given: &[&str], names: &Conditions) -> String {
    let mut out = Vec::new();
    for rule in rules {
        match rule {
            Said::Set(name, _) if given.contains(&name.as_str()) => {}
            Said::Set(name, value) => out.push(format!("set {name} = {value}")),
            Said::When(cond, inner) => {
                let inner = write(inner, given, names);
                let parts = if names.taken.is_empty() {
                    vec![cond.as_str()]
                } else {
                    parts(cond)
                };
                let nested = parts.iter().rev();
                out.push(nested.fold(inner, |inner, part| {
                    let part = source::substituted(part, &names.taken);
                    let part = source::substituted(&part, &names.own);
                    format!("when {part} {{ {inner} }}")
                }));
            }
        }
    }
    out.join("  ")
}

/// Moves the rules that came from templates to their place. Gives how many templates there were.
pub fn settle(program: &mut Program) -> usize {
    let mut mover = Mover {
        types: &program.types,
        count: 0,
    };
    for comp in program.comps.iter_mut() {
        walk_component(&mut mover, comp);
    }
    mover.count
}

struct Mover<'a> {
    types: &'a TypeTable,
    count: usize,
}

impl VisitorMut for Mover<'_> {
    fn node(&mut self, block: BlockId, node: &mut Node) {
        self.place(&mut node.attrs, &mut node.rules);
        walk_node(self, block, node);
    }
    fn comp_use(&mut self, used: &mut CompUse) {
        self.place(&mut used.outer, &mut used.outer_rules);
        walk_comp_use(self, used);
    }
}

/// The number of a mark, and what else has to hold. Without a mark, the condition as it was.
fn unmarked(cond: StyleCond) -> std::result::Result<(u64, Vec<StyleCond>), Box<StyleCond>> {
    let number = |c: &StyleCond| match c {
        StyleCond::WindowWidth(None, Some(below)) if (FIRST..FACTS).contains(below) => {
            Some(*below as u64)
        }
        _ => None,
    };
    if let Some(mark) = number(&cond) {
        return Ok((mark, Vec::new()));
    }
    match cond {
        StyleCond::All(mut parts) => match parts.first().and_then(number) {
            Some(mark) => {
                parts.remove(0);
                Ok((mark, parts))
            }
            None => Err(Box::new(StyleCond::All(parts))),
        },
        other => Err(Box::new(other)),
    }
}

/// Puts `hovered` and the like back.
fn with_facts(cond: StyleCond) -> StyleCond {
    match cond {
        StyleCond::WindowWidth(None, Some(below)) if below >= FACTS => {
            let is_it = |fact: &&Interaction| **fact as u64 == (below - FACTS) as u64;
            StyleCond::Interaction(
                *Interaction::ALL
                    .iter()
                    .find(is_it)
                    .expect("the number was made from one"),
            )
        }
        StyleCond::Not(inner) => StyleCond::Not(Box::new(with_facts(*inner))),
        StyleCond::All(parts) => StyleCond::All(parts.into_iter().map(with_facts).collect()),
        StyleCond::Any(parts) => StyleCond::Any(parts.into_iter().map(with_facts).collect()),
        other => other,
    }
}

impl Mover<'_> {
    fn place(&mut self, attrs: &mut Vec<Attr>, rules: &mut Vec<Rule>) {
        // Of each template, what always holds and what depends on something. They stand in their order.
        let mut templates: Vec<(u64, Vec<Attr>, Vec<Rule>)> = Vec::new();
        let mut others = Vec::new();
        for rule in std::mem::take(rules) {
            match unmarked(with_facts(rule.cond)) {
                Err(cond) => others.push(Rule {
                    cond: *cond,
                    attrs: rule.attrs,
                }),
                Ok((mark, mut parts)) => {
                    if templates.last().is_none_or(|t| t.0 != mark) {
                        templates.push((mark, Vec::new(), Vec::new()));
                    }
                    let own = templates.last_mut().unwrap();
                    match parts.len() {
                        0 => own.1.extend(rule.attrs),
                        1 => own.2.push(Rule {
                            cond: parts.remove(0),
                            attrs: rule.attrs,
                        }),
                        _ => own.2.push(Rule {
                            cond: StyleCond::All(parts),
                            attrs: rule.attrs,
                        }),
                    }
                }
            }
        }
        self.count += templates.len();
        let given = std::mem::take(attrs);
        for (_, own_attrs, own_rules) in templates {
            self.over(attrs, rules, own_attrs, own_rules);
        }
        self.over(attrs, rules, given, others);
    }

    /// Puts a stronger source on top, as `Sheet::over` in the checker does.
    fn over(
        &self,
        attrs: &mut Vec<Attr>,
        rules: &mut Vec<Rule>,
        stronger: Vec<Attr>,
        stronger_rules: Vec<Rule>,
    ) {
        let mut leaving = Vec::new();
        for attr in stronger {
            let is_known = attrs
                .iter()
                .chain(rules.iter().flat_map(|r| &r.attrs))
                .any(|a| a.prop == attr.prop);
            if is_known && matches!(self.types.get(attr.value.expr.ty), Ty::Optional(_)) {
                leaving.push(attr);
                continue;
            }
            attrs.retain(|a| a.prop != attr.prop);
            for rule in rules.iter_mut() {
                rule.attrs.retain(|a| a.prop != attr.prop);
            }
            rules.retain(|r| !r.attrs.is_empty());
            attrs.push(attr);
        }
        if !leaving.is_empty() {
            rules.push(Rule {
                cond: StyleCond::All(Vec::new()),
                attrs: leaving,
            });
        }
        rules.extend(stronger_rules);
    }
}
