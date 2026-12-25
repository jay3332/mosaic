//! What decides which text is shown: the language, then a number or what `by` gives. It is made from the translations before there is any
//! code, so that parts of a text can be decided each for itself, and what decides nothing is left out.

use mosaic_locale::Form;
use mosaic_locale::files::{Case, Forms, Message, Said, Used};

/// One of several things.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Choice<T> {
    /// There is nothing to choose.
    Is(T),
    /// The first arm whose keys have what is asked for, or else the rest.
    By(Test, Vec<(Vec<u64>, Choice<T>)>, Box<Choice<T>>),
}

/// What decides.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Test {
    /// The place of the language in the list of the program.
    Language,
    /// The number in this hole of the text itself.
    Exactly(usize),
    /// Its form in a language, as the number of a [`Form`].
    Form(usize, String),
    /// The case that `by` gives, by its place in the enum. Of a `bool`, 1 is `true`.
    Case,
}

impl<T: Clone + PartialEq> Choice<T> {
    /// Puts choices together. Those that are `None` never come, and those that are like the rest aren't looked for.
    pub fn new(
        test: &Test,
        arms: impl IntoIterator<Item = (u64, Option<Choice<T>>)>,
        rest: Option<Choice<T>>,
    ) -> Option<Choice<T>> {
        let mut all: Vec<(Vec<u64>, Choice<T>)> = Vec::new();
        for (key, then) in arms {
            let Some(then) = then else {
                continue;
            };
            match all.iter_mut().find(|(_, other)| *other == then) {
                Some((keys, _)) => keys.push(key),
                None => all.push((vec![key], then)),
            }
        }
        let rest = match rest {
            Some(rest) => rest,
            None => all.pop()?.1,
        };
        all.retain(|(_, then)| *then != rest);
        Some(if all.is_empty() {
            rest
        } else {
            Choice::By(test.clone(), all, Box::new(rest))
        })
    }

    /// The same choice between something else. `None` is what never comes.
    pub fn map<U: Clone + PartialEq>(
        &self,
        f: &mut dyn FnMut(&T) -> Option<U>,
    ) -> Option<Choice<U>> {
        match self {
            Choice::Is(value) => f(value).map(Choice::Is),
            Choice::By(test, arms, rest) => {
                let mut all = Vec::new();
                for (keys, then) in arms {
                    let then = then.map(f);
                    all.extend(keys.iter().map(|key| (*key, then.clone())));
                }
                let rest = rest.map(f);
                Choice::new(test, all, rest)
            }
        }
    }

    pub fn each(&self, f: &mut dyn FnMut(&T)) {
        match self {
            Choice::Is(value) => f(value),
            Choice::By(_, arms, rest) => {
                arms.iter().for_each(|(_, then)| then.each(f));
                rest.each(f);
            }
        }
    }

    /// Everything that decides something.
    pub fn each_test(&self, f: &mut dyn FnMut(&Test)) {
        if let Choice::By(test, arms, rest) = self {
            f(test);
            arms.iter().for_each(|(_, then)| then.each_test(f));
            rest.each_test(f);
        }
    }
}

impl Choice<Message> {
    /// The translation of a text into a language. It is finished and fits the text.
    pub fn of(used: &Used, said: &Said, language: &str) -> Option<Self> {
        Choice::within(used, said, language, !used.cases.is_empty())
    }

    /// `is_by`: nothing further out has asked for the case yet.
    fn within(used: &Used, said: &Said, language: &str, is_by: bool) -> Option<Self> {
        let forms = match said {
            Said::Nothing => return None,
            Said::Text(text) => return Some(Choice::Is(text.clone())),
            Said::Forms(forms) => forms,
        };
        if forms.by.is_none() && is_by {
            let then = |said| Choice::within(used, said, language, false);
            let named = |name: &str| {
                let mut cases = forms.cases.iter();
                cases.find(|(case, _)| case.name() == name)
            };
            let cases = used.cases.iter().enumerate();
            let arms = cases.filter_map(|(i, name)| Some((i as u64, then(&named(name)?.1))));
            let rest = named("other").and_then(|(_, said)| then(said));
            return Choice::new(&Test::Case, arms, rest);
        }
        let only = used.numbers.first().map(|number| &number.hole);
        let number = forms.by.as_ref().or(only)?;
        let hole = used.text.holes().position(|hole| hole == number)?;
        Choice::by_number(used, forms, hole, language, is_by)
    }

    fn by_number(
        used: &Used,
        forms: &Forms,
        hole: usize,
        language: &str,
        is_by: bool,
    ) -> Option<Self> {
        let then = |said| Choice::within(used, said, language, is_by);
        let (mut exact, mut others, mut rest) = (Vec::new(), Vec::new(), None);
        for (case, said) in &forms.cases {
            match case {
                Case::Exactly(number) => exact.push((*number, then(said))),
                Case::Form(Form::Other) => rest = then(said),
                Case::Form(form) => others.push((*form as u64, then(said))),
                Case::Named(_) => {}
            }
        }
        let others = Choice::new(&Test::Form(hole, language.to_owned()), others, rest);
        Choice::new(&Test::Exactly(hole), exact, others)
    }
}
