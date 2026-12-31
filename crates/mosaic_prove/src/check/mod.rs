//! What `mosaic check` says about the views and kernels of a program, as diagnostics.
//!
//! | Code | Asked of |
//! |---|---|
//! | `spec.refuted`, `spec.unknown`, `spec.contradiction` | Every `spec` |
//! | the same with [`Options::strict`] | `fits(self)`, for widths from 320 to 7680 px, of every component without a `given` for its width |
//! | `layout.overflow` | The same components otherwise. A warning, only if there is an example with texts of usual length |
//! | `kernel.refuted`, `kernel.unknown`, `kernel.too_many_inputs` | Every `impl` of a kernel |
//!
//! `fits(self)` takes for granted here that whatever is passed to a component fits where the component puts it and doesn't fill the height:
//! whoever passes it is asked as well. The window is at least 320 by 256 px.

mod place;
mod strict;
mod words;

use mosaic_base::{Diagnostic, Severity, SourceMap, Span};
use mosaic_ir::{Code, CompId, KernelId, Spec};

use crate::answer::{Fact, Reason, Refutation, Verdict};
use crate::fix::{Wanted, fixes};
use crate::prove::{Assumed, Met, Prover, Shared, SpecAnswer, WIDTHS};
use crate::spec::place_name;
pub(crate) use place::Places;
use strict::{Asked, without};
use words::{Words, px};

/// What `fits(self)` takes for granted where nobody wrote a `spec`.
const TO_FIT: Assumed = Assumed {
    used_well: true,
    usual_window: true,
    usual_texts: false,
};

/// The most lines of a component that are reported.
const MOST_CROWDED: usize = 4;

/// What to look for.
#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Everything has to fit.
    pub strict: bool,
    /// Look for changes that help, which takes a proof for each that is tried.
    pub fixes: bool,
    /// Warn about lines that can overflow.
    pub overflow: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            strict: false,
            fixes: true,
            overflow: true,
        }
    }
}

/// Finds what is wrong with the components and kernels of a program.
pub struct Checker<'a, 'p> {
    prover: &'a Prover<'p>,
    sources: &'a SourceMap,
    options: Options,
}

impl<'a, 'p> Checker<'a, 'p> {
    /// `sources` are the files that the spans of the program are about.
    pub fn new(prover: &'a Prover<'p>, sources: &'a SourceMap, options: Options) -> Self {
        Self {
            prover,
            sources,
            options,
        }
    }

    /// Checks every component and kernel that isn't part of the library.
    pub fn program(&self) -> Vec<Diagnostic> {
        let program = self.prover.program;
        let comps = program.comps.indices();
        let own = comps.filter(|comp| !self.is_library(*comp));
        let mut all: Vec<Diagnostic> = own.flat_map(|comp| self.component(comp)).collect();
        let kernels = program.kernels.indices();
        let own = kernels.filter(|id| {
            let reference = program.kernels[*id].reference;
            !self.is_from_library(program.funcs[reference].span)
        });
        all.extend(own.flat_map(|id| self.kernel(id)));
        all
    }

    /// Checks one kernel.
    pub fn kernel(&self, id: KernelId) -> Vec<Diagnostic> {
        let answers = self.prover.kernel(id);
        let wrong = answers.iter().filter_map(|answer| answer.diagnostic());
        wrong.collect()
    }

    /// Checks one component.
    pub fn component(&self, comp: CompId) -> Vec<Diagnostic> {
        self.component_with(comp, &self.prover.component(comp))
    }

    /// The same if it is known already what [`Prover::component`] says, which can take a while.
    pub fn component_with(&self, comp: CompId, answers: &[SpecAnswer]) -> Vec<Diagnostic> {
        let program = self.prover.program;
        let specs = &program.comps[comp].specs;
        let mut look = Look {
            checker: self,
            comp,
            words: self.words(comp),
            proved: Vec::new(),
        };
        for (spec, answer) in specs.iter().zip(answers) {
            look.remember(spec, answer);
        }
        let mut all = Vec::new();
        for (spec, answer) in specs.iter().zip(answers) {
            all.extend(look.spec(spec, answer));
        }
        if self.options.strict {
            all.extend(look.fits());
        } else if self.options.overflow {
            all.extend(look.overflow());
        }
        all
    }

    fn is_library(&self, comp: CompId) -> bool {
        self.is_from_library(self.prover.program.comps[comp].span)
    }

    fn is_from_library(&self, span: Span) -> bool {
        self.sources.file(span.file).path.starts_with("std/")
    }

    fn words(&self, comp: CompId) -> Words<'a, 'p> {
        Words {
            program: self.prover.program,
            sources: self.sources,
            places: Places::new(self.prover, comp),
        }
    }
}

/// One component that is looked at.
struct Look<'c, 'a, 'p> {
    checker: &'c Checker<'a, 'p>,
    comp: CompId,
    words: Words<'a, 'p>,
    /// Statements that are proved, with their conditions.
    proved: Vec<(&'p [Code], &'p Code)>,
}

impl<'p> Look<'_, '_, 'p> {
    fn remember(&mut self, spec: &'p Spec, answer: &SpecAnswer) {
        if let SpecAnswer::Answers(answers) = answer {
            for (answer, statement) in answers.iter().zip(&spec.asserts) {
                if answer.verdict.is_proved() {
                    self.proved.push((&spec.givens, statement));
                }
            }
        }
    }

    /// Every statement that isn't proved.
    fn spec(&self, spec: &Spec, answer: &SpecAnswer) -> Vec<Diagnostic> {
        let answers = match answer {
            SpecAnswer::Answers(answers) => answers,
            SpecAnswer::Contradiction => return vec![self.contradiction(&spec.givens)],
            SpecAnswer::Unknown(reasons) => {
                let message = "it isn't known whether any input meets the conditions of this spec";
                return vec![self.words.unsure(spec.span, message, reasons)];
            }
        };
        let mut all = Vec::new();
        for (answer, statement) in answers.iter().zip(&spec.asserts) {
            match &answer.verdict {
                Verdict::Proved(_) => {}
                Verdict::Refuted(r) => {
                    let found = self.words.refuted(statement, r);
                    let assumed = Assumed::default();
                    all.push(self.with_fixes(found, &spec.givens, statement, assumed, r));
                }
                Verdict::Unknown(reasons) => all.push(self.words.unknown(statement, reasons)),
            }
        }
        all
    }

    /// Adds changes that make a statement right.
    fn with_fixes(
        &self,
        mut found: Diagnostic,
        givens: &[Code],
        statement: &Code,
        assumed: Assumed,
        r: &Refutation,
    ) -> Diagnostic {
        if self.checker.options.fixes {
            let wanted = Wanted {
                comp: self.comp,
                givens,
                statement,
                kept: &self.proved,
                assumed,
            };
            let (prover, sources) = (self.checker.prover, self.checker.sources);
            found.fixes = fixes(prover, sources, &wanted, &self.words.places, r);
        }
        found
    }

    /// Points at conditions that exclude each other, without those that have nothing to do with it.
    fn contradiction(&self, givens: &[Code]) -> Diagnostic {
        let mut needed: Vec<Code> = givens.to_vec();
        for given in givens {
            let mut others = needed.clone();
            others.retain(|other| other.expr.span != given.expr.span);
            if others.len() < needed.len() && self.excludes_all(&others) {
                needed = others;
            }
        }
        let span = needed.last().or(givens.last()).map(|given| given.expr.span);
        let message = match needed.len() {
            1 => "no input meets this condition, so nothing is checked",
            _ => "no input meets these conditions together, so nothing is checked",
        };
        let mut found = Diagnostic::error("spec.contradiction", span.unwrap_or_default(), message);
        let others = needed.len().saturating_sub(1);
        for given in &needed[..others] {
            found = found.label(given.expr.span, "together with this one");
        }
        found
    }

    fn excludes_all(&self, givens: &[Code]) -> bool {
        let mut shared = Shared::new([]);
        self.checker.prover.met(self.comp, givens, &mut shared) == Met::No
    }

    /// Every line or other view out of which something sticks, with an example for each. The second part is why it isn't known whether there
    /// are more.
    fn crowded<'q>(
        &self,
        prover: &Prover<'q>,
        givens: &[Code],
        inside: &Code,
        shared: &mut Shared<'_, 'q>,
    ) -> Crowded {
        let mut found = Crowded::default();
        loop {
            let others = without(inside, &found.places);
            match prover.decide(self.comp, givens, &others, shared) {
                Verdict::Proved(_) => break,
                Verdict::Unknown(reasons) => {
                    found.open = Some(reasons);
                    break;
                }
                Verdict::Refuted(_) if found.places.len() == MOST_CROWDED => {
                    found.has_more = true;
                    break;
                }
                Verdict::Refuted(r) => {
                    let around = r.parts.iter().find_map(|part| match &part.fact {
                        Fact::SticksOut(_, around, ..) => Places::find(&r.boxes, around),
                        _ => None,
                    });
                    let place = around.map(|view| place_name(&view.path, view.span));
                    found.examples.push(*r);
                    // Without a place it would be the same again.
                    let Some(place) = place else { break };
                    found.places.push(place);
                }
            }
        }
        found
    }

    /// The diagnostics for what [`Look::crowded`] found. A change has to help one of them and to leave alone what isn't among them.
    fn say_crowded(&self, givens: &[Code], inside: &Code, found: &Crowded) -> Vec<Diagnostic> {
        let examples = found.examples.iter().enumerate();
        let said = examples.map(|(at, r)| {
            let mut others = found.places.clone();
            if at < others.len() {
                others.remove(at);
            }
            let said = at_view(self.words.refuted(inside, r));
            self.with_fixes(said, givens, &without(inside, &others), TO_FIT, r)
        });
        said.collect()
    }

    /// Where the component has its name.
    fn name_span(&self) -> Span {
        let comp = &self.checker.prover.program.comps[self.comp];
        let code = self.checker.sources.slice(comp.span);
        let name = comp.name.as_str();
        let at = code.find(name).map_or(0, |at| at as u32);
        Span {
            start: comp.span.start + at,
            end: comp.span.start + at + name.len() as u32,
            ..comp.span
        }
    }

    /// `mosaic check --strict`
    fn fits(&self) -> Vec<Diagnostic> {
        let program = self.checker.prover.program;
        let Some(asked) = Asked::of(program, self.comp) else {
            return Vec::new();
        };
        let prover = self.checker.prover.assuming(TO_FIT);
        let givens = &[];
        let mut shared = Shared::new([&asked.inside, &asked.whole]);
        let found = self.crowded(&prover, givens, &asked.inside, &mut shared);
        let mut all = self.say_crowded(givens, &asked.inside, &found);
        let mut open = found.open;
        match prover.decide(self.comp, givens, &asked.whole, &mut shared) {
            Verdict::Proved(_) => {}
            Verdict::Refuted(r) => {
                let mut said = at_view(self.words.refuted(&asked.whole, &r));
                let when = said
                    .message
                    .find(" when ")
                    .map_or("", |at| &said.message[at..]);
                let name = &program.comps[self.comp].name;
                said.message = format!("a text of `{name}` is cut without a sign{when}");
                all.push(self.with_fixes(said, givens, &asked.whole, TO_FIT, &r));
            }
            Verdict::Unknown(reasons) => open = open.or(Some(reasons)),
        }
        if let Some(reasons) = open {
            let comp = &program.comps[self.comp];
            let message = format!("it isn't known whether everything in `{}` fits", comp.name);
            all.push(self.words.unsure(self.name_span(), &message, &reasons));
        }
        if found.has_more {
            let name = &program.comps[self.comp].name;
            let message = format!(
                "it isn't known what else sticks out in `{name}`: stopped after {MOST_CROWDED} findings"
            );
            all.push(self.words.unsure(self.name_span(), &message, &[]));
        }
        let [least, most] = WIDTHS.map(|width| px(width as f64));
        let note = format!(
            "`--strict` asks this for widths from {least} to {most}. A `given self.width in …` in a `spec` says what the component is made for"
        );
        all.into_iter()
            .map(|said| said.note(note.clone()))
            .collect()
    }

    /// The warnings for lines whose children need more space than there is, with texts of usual length.
    fn overflow(&self) -> Vec<Diagnostic> {
        let Some(asked) = Asked::of(self.checker.prover.program, self.comp) else {
            return Vec::new();
        };
        let prover = self.checker.prover.assuming(Assumed {
            usual_texts: true,
            ..TO_FIT
        });
        let mut shared = Shared::new([&asked.in_line]);
        let found = self.crowded(&prover, &[], &asked.in_line, &mut shared);
        let mut all = self.say_crowded(&[], &asked.in_line, &found);
        if found.has_more
            && let Some(last) = all.pop()
        {
            let note = format!("stopped after {MOST_CROWDED} findings: there is more");
            all.push(last.note(note));
        }
        for said in &mut all {
            said.code = "layout.overflow";
            said.severity = Severity::Warning;
        }
        all.retain(|said| !self.is_allowed(said));
        all
    }

    /// Whether the program says at this place that the warning is wrong there. The checker has looked at what it says.
    fn is_allowed(&self, said: &Diagnostic) -> bool {
        let text = &self.checker.sources.file(said.span.file).text;
        text.contains("@allow(")
            && mosaic_syntax::parse(said.span.file, text)
                .module
                .is_allowed(said.code, said.span)
    }
}

/// Views out of which something sticks.
#[derive(Default)]
struct Crowded {
    /// Their names, see [`place_name`].
    places: Vec<String>,
    /// One for each, in the same order. The last one may be without a place.
    examples: Vec<Refutation>,
    /// Something else sticks out, too.
    has_more: bool,
    open: Option<Vec<Reason>>,
}

/// Nobody wrote the statement, so the message is about the first view that it is about.
fn at_view(mut found: Diagnostic) -> Diagnostic {
    if found.labels.is_empty() {
        return found;
    }
    let view = found.labels.remove(0);
    found.span = view.span;
    if !found.notes.iter().any(|note| note.starts_with(words::LINE)) {
        let itself = view.message.replacen("this", "it", 1);
        found.notes.insert(0, itself);
    }
    found
}
