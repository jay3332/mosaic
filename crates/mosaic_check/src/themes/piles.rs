//! Themes that lie on each other.
//!
//! `theme: T` inside of a part with another theme keeps what that one says and `T` doesn't. All themes at a place are its pile. This finds every pile
//! that there can be, and makes a theme of each that isn't a whole theme already: with a value for every token, so that nobody behind the checker has
//! to look for one in a pile. [`mosaic_ir::Program::laid`] says which one a theme makes of what is around it.
//!
//! A program in which no theme lies on another one that says more has none of this.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mosaic_abi::PropId;
use mosaic_base::{Idx, IndexVec, Symbol};
use mosaic_ir::stacks::{self, Lay, PileId, Places, Window};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{Attr, Const, Expr, ExprKind, FuncId, Laid, Theme, ThemeId, TyId};

use super::ThemeInfo;
use crate::checker::Checker;
use crate::decl::Owner;
use crate::hash::Map;

/// A theme as a `theme:` gives it: with `Some`, the form that the running program makes of it.
type Said = (ThemeId, Option<bool>);

/// More piles than this only come from a component that shows itself, with many themes that take turns. The rest are whole themes.
const MOST: usize = 4000;

/// All piles while they are looked for.
struct Piles {
    /// What each theme is made of: itself, and the ones that it extends.
    chains: Vec<Vec<ThemeId>>,
    /// The dark and light forms that aren't written.
    is_form: Vec<bool>,
    /// The forms that the running program makes.
    forms: Map<(ThemeId, bool), ThemeId>,
    /// The sheets of each pile, the highest first.
    sheets: Vec<Vec<ThemeId>>,
    numbers: Map<Vec<ThemeId>, PileId>,
    /// What each theme makes of the piles on which it can lie.
    laid: Map<(PileId, Said), PileId>,
    /// Those of windows, and what the app or a test calls them.
    starts: Vec<(PileId, Said)>,
    /// The functions of each theme, each with the first one that it takes the place of.
    families: Vec<Vec<(FuncId, FuncId)>>,
}

impl Piles {
    fn number(&mut self, sheets: Vec<ThemeId>) -> PileId {
        if let Some(known) = self.numbers.get(&sheets) {
            return *known;
        }
        let id = PileId::new(self.sheets.len());
        self.sheets.push(sheets.clone());
        self.numbers.insert(sheets, id);
        id
    }

    /// The form of a theme that isn't written, if it is one: the theme, and the sheet on top.
    fn parts(&self, (theme, form): Said) -> (ThemeId, Option<ThemeId>) {
        match form.and_then(|dark| self.forms.get(&(theme, dark))) {
            Some(form) => (self.chains[form.index()][1], Some(*form)),
            None if self.is_form[theme.index()] => (self.chains[theme.index()][1], Some(theme)),
            None => (theme, None),
        }
    }

    /// The pile after `theme: said` on one with these sheets.
    fn put(&self, sheets: &[ThemeId], said: Said) -> Vec<ThemeId> {
        let (theme, form) = self.parts(said);
        let chain = self.chains[theme.index()].iter();
        let mut new: Vec<ThemeId> = if sheets.contains(&theme) {
            vec![theme]
        } else {
            let new = chain.take_while(|id| !sheets.contains(id));
            new.copied().collect()
        };
        // A form says one thing, and so does this one.
        let is_hidden = |id: &ThemeId| form.is_some() && self.is_form[id.index()];
        let below = sheets.iter().filter(|id| **id != theme && !is_hidden(id));
        new.extend(below);
        if let Some(form) = form {
            new.insert(0, form);
        }
        new
    }

    fn whole(&mut self, said: Said) -> PileId {
        let sheets = self.put(&[], said);
        self.number(sheets)
    }

    fn start(&mut self, said: Said) -> PileId {
        let pile = self.whole(said);
        if !self.starts.contains(&(pile, said)) {
            self.starts.push((pile, said));
        }
        pile
    }
}

impl Lay for Piles {
    fn on(&mut self, pile: PileId, theme: ThemeId, is_dark: Option<bool>) -> PileId {
        let said = (theme, is_dark);
        if let Some(known) = self.laid.get(&(pile, said)) {
            return *known;
        }
        let gives = if self.sheets.len() < MOST {
            let sheets = self.put(&self.sheets[pile.index()], said);
            self.number(sheets)
        } else {
            self.whole(said)
        };
        self.laid.insert((pile, said), gives);
        gives
    }

    fn alone(&mut self, theme: ThemeId, is_dark: Option<bool>) -> PileId {
        self.start((theme, is_dark))
    }
}

/// What decides all values in a pile: who gives each token, the template of each component, and each function.
type Givers = Vec<u32>;

impl Checker<'_> {
    /// Makes a theme of every pile that can be in force and isn't one already. The code of the whole program must be there.
    pub fn lay_themes(&mut self) {
        if !has_parts(&self.program) {
            return;
        }
        // `Base.dark` is the same theme as `BaseDark`, but not the same on others: it brings `Base` to the top.
        let written = self.exact_forms();
        let mut piles = self.find_piles();
        if !written.is_empty() {
            let needed: Vec<bool> = written
                .iter()
                .map(|(exact, declared)| self.is_needed(&mut piles, *exact, *declared))
                .collect();
            if needed.contains(&false) {
                let back = written.iter().zip(needed).filter(|(_, is)| !is);
                let back: Map<ThemeId, ThemeId> = back.map(|(pair, _)| *pair).collect();
                self.rename_themes(&|_, id| back.get(&id).copied());
                piles = self.find_piles();
            }
        }
        let first = ThemeId::new(self.themes.infos.len());
        self.name_piles(&mut piles);
        self.fill_themes(first);
    }

    /// Gives `T.dark` a theme of its own where it has that of a declared one. Gives each new one with that.
    fn exact_forms(&mut self) -> Vec<(ThemeId, ThemeId)> {
        let formed = std::mem::take(&mut self.themes.formed);
        let mut all: Vec<_> = formed.values().copied().collect();
        all.sort_unstable();
        all.dedup();
        let mut exact: Map<(ThemeId, bool), ThemeId> = Map::default();
        let mut pairs = Vec::new();
        for (theme, dark) in all {
            let declared = self.theme_form(theme, dark);
            let form = self.made_form(theme, dark);
            exact.insert((theme, dark), form);
            if let Some(place) = self.themes.named.get(&declared).copied() {
                self.themes.named.entry(form).or_insert(place);
            }
            pairs.push((form, declared));
        }
        if !pairs.is_empty() {
            self.rename_themes(&|span, _| exact.get(formed.get(&span)?).copied());
        }
        pairs
    }

    /// Whether the two aren't the same somewhere.
    fn is_needed(&self, piles: &mut Piles, exact: ThemeId, declared: ThemeId) -> bool {
        let around = piles.laid.keys().filter(|(_, said)| said.0 == exact);
        let around: Vec<PileId> = around.map(|(pile, _)| *pile).collect();
        around.into_iter().any(|pile| {
            let both = [exact, declared]
                .map(|theme| piles.put(&piles.sheets[pile.index()], (theme, None)));
            let [a, b] = both.map(|sheets| self.givers(piles, &sheets));
            a != b
        })
    }

    /// Changes which theme an expression names.
    fn rename_themes(&mut self, new: &dyn Fn(mosaic_base::Span, ThemeId) -> Option<ThemeId>) {
        struct Rename<'n> {
            ty: TyId,
            new: &'n dyn Fn(mosaic_base::Span, ThemeId) -> Option<ThemeId>,
        }
        impl VisitorMut for Rename<'_> {
            fn expr(&mut self, e: &mut Expr) {
                if e.ty == self.ty
                    && let ExprKind::Const(Const::Int(number)) = &mut e.kind
                    && let Ok(id) = u32::try_from(*number)
                    && let Some(id) = (self.new)(e.span, ThemeId(id))
                {
                    *number = i128::from(id.0);
                }
                write::walk_expr(self, e);
            }
        }
        if let Some(ty) = self.theme_ty() {
            write::walk_program(&mut Rename { ty, new }, &mut self.program);
        }
    }

    fn find_piles(&mut self) -> Piles {
        let mut forms: Map<(ThemeId, bool), ThemeId> = Map::default();
        for (theme, form) in stacks::named(&self.program) {
            if let Some(dark) = form {
                forms.insert((theme, dark), self.made_form(theme, dark));
            }
        }
        let windows = self.window_themes();
        for (theme, form) in windows {
            if let Some(dark) = form {
                forms.insert((theme, dark), self.made_form(theme, dark));
            }
        }
        let themes = self.themes.infos.indices();
        let mut piles = Piles {
            chains: themes.map(|id| self.theme_chain(id).collect()).collect(),
            is_form: self
                .themes
                .infos
                .iter()
                .map(|info| info.item.is_none())
                .collect(),
            forms,
            sheets: Vec::new(),
            numbers: Map::default(),
            laid: Map::default(),
            starts: Vec::new(),
            families: self.families(),
        };
        let windows = windows.map(|said| piles.start(said));
        Places::find(&self.program, &mut piles, &windows, true);
        piles
    }

    /// The themes that windows have.
    fn window_themes(&self) -> [Said; 4] {
        let stacks = stacks::Stacks::of(&self.program);
        Window::ALL.map(|window| {
            let pile = stacks.window(window);
            (stacks.top(pile), stacks.form(pile))
        })
    }

    fn givers(&self, piles: &Piles, sheets: &[ThemeId]) -> Givers {
        const NOBODY: u32 = u32::MAX;
        let dark = self.dark_token();
        let mut givers = Vec::new();
        for token in self
            .program
            .tokens
            .indices()
            .filter(|id| !self.is_hidden(*id))
        {
            let mut giver = NOBODY;
            for sheet in sheets {
                let info = &self.themes.infos[*sheet];
                if Some(token) == dark {
                    // Whoever says it in the same way is the same.
                    if let Some(is_dark) =
                        [false, true].into_iter().find(|is| self.is_form(info, *is))
                    {
                        giver = NOBODY - 1 - u32::from(is_dark);
                        break;
                    }
                }
                if info.tokens.contains_key(&token) {
                    giver = sheet.0;
                    break;
                }
            }
            givers.push(giver);
        }
        let mut comps: Vec<_> = self.themes.uses.iter().map(|of| of.on).collect();
        comps.sort_unstable();
        comps.dedup();
        for on in comps {
            let uses =
                |id: &&ThemeId| (self.themes.uses.iter()).any(|of| of.theme == **id && of.on == on);
            givers.push(sheets.iter().find(uses).map_or(NOBODY, |id| id.0));
        }
        let mut replaced: Vec<_> = replaced_in(piles, sheets).into_iter().collect();
        replaced.sort_unstable();
        givers.extend(replaced.into_iter().flat_map(|(from, to)| [from.0, to.0]));
        givers
    }

    /// The functions of each theme, each with the first one that it takes the place of, which can be itself.
    fn families(&self) -> Vec<Vec<(FuncId, FuncId)>> {
        let mut families = vec![Vec::new(); self.themes.infos.len()];
        let mut firsts: Map<FuncId, FuncId> = Map::default();
        // Themes come after those that they extend, and so do their functions.
        for (id, info) in self.funcs.iter_enumerated() {
            let Owner::Theme(theme) = info.owner else {
                continue;
            };
            let base = self.themes.infos[theme].base;
            let before = base.and_then(|base| {
                let funcs = &self.themes.infos[base].funcs;
                let name = funcs.iter().find(|(name, _)| self.has_name(id, **name));
                name.map(|(_, before)| *before)
            });
            let before = before.filter(|before| self.have_same_type(*before, id));
            let first = before.and_then(|before| firsts.get(&before).copied());
            firsts.insert(id, first.unwrap_or(id));
            families[theme.index()].push((id, first.unwrap_or(id)));
        }
        families
    }

    fn has_name(&self, func: FuncId, name: Symbol) -> bool {
        let full = self.program.funcs[func].name.as_str();
        full.rsplit_once('.')
            .is_some_and(|(_, last)| last == name.as_str())
    }

    /// Makes the themes that aren't there, and writes down what lies on what.
    fn name_piles(&mut self, piles: &mut Piles) {
        let classes = self.classes(piles);
        let ids = self.themes_of(piles, &classes);
        let id_of = |pile: PileId| ids[classes[pile.index()]];
        // A window has the number that the app says, which can be another one for the same.
        let mut names: Map<PileId, BTreeSet<Said>> = Map::default();
        for (pile, said) in &piles.starts {
            names.entry(*pile).or_default().insert(*said);
        }
        let mut laid = BTreeSet::new();
        for ((around, said), gives) in &piles.laid {
            let gives = id_of(*gives);
            if (gives, None) == *said {
                continue;
            }
            let own = names.get(around).into_iter().flatten().copied();
            for around in own.chain([(id_of(*around), None)]) {
                laid.insert(Laid {
                    around,
                    theme: *said,
                    gives,
                });
            }
        }
        self.program.laid = laid.into_iter().collect();
        // Which of them the program itself shows, and which ones only its tests do.
        let windows = self.window_themes();
        let has_terminal = self.themes.app.is_some_and(|app| app.has_terminal);
        let count = if has_terminal { 4 } else { 2 };
        let windows: Vec<PileId> = windows[..count]
            .iter()
            .map(|said| piles.whole(*said))
            .collect();
        let [program, tests] = [false, true].map(|has_tests| {
            let places = Places::find(&self.program, piles, &windows, has_tests);
            let all: BTreeSet<ThemeId> = places.all().map(id_of).collect();
            all
        });
        let mut from: BTreeMap<ThemeId, ThemeId> = BTreeMap::new();
        for ((_, said), gives) in &piles.laid {
            let theme = piles.forms.get(&(said.0, said.1 == Some(true)));
            let said = theme.filter(|_| said.1.is_some()).unwrap_or(&said.0);
            let first = from.entry(id_of(*gives)).or_insert(*said);
            *first = (*first).min(*said);
        }
        let all = tests.union(&program);
        let all = all.map(|id| Reached {
            theme: *id,
            from: from.get(id).copied(),
            is_of_test: !program.contains(id),
        });
        self.themes.reached = Some(all.collect());
    }

    /// Piles that can't be told apart, by the same number.
    fn classes(&self, piles: &Piles) -> Vec<usize> {
        let mut known: Map<Givers, usize> = Map::default();
        let mut of: Vec<usize> = Vec::with_capacity(piles.sheets.len());
        for sheets in &piles.sheets {
            let next = known.len();
            of.push(*known.entry(self.givers(piles, sheets)).or_insert(next));
        }
        let mut count = known.len();
        let mut steps: Vec<_> = piles.laid.iter().collect();
        steps.sort_unstable();
        // Two that are the same have to stay so under each theme that lies on both.
        loop {
            let mut ways: Map<(usize, Said), Vec<usize>> = Map::default();
            let mut split = None;
            for ((pile, said), gives) in &steps {
                let gives = of[gives.index()];
                let ways = ways.entry((of[pile.index()], *said)).or_default();
                if !ways.contains(&gives) {
                    ways.push(gives);
                }
                if ways.len() > 1 && ways[0] != gives {
                    split = Some((of[pile.index()], *said, gives));
                    break;
                }
            }
            let Some((class, said, to)) = split else {
                return of;
            };
            let differ: Vec<usize> = steps
                .iter()
                .filter(|((pile, s), gives)| {
                    of[pile.index()] == class && *s == said && of[gives.index()] == to
                })
                .map(|((pile, _), _)| pile.index())
                .collect();
            differ.into_iter().for_each(|pile| of[pile] = count);
            count += 1;
        }
    }

    /// The theme for each of these: one that is the same as a whole, or a new one.
    fn themes_of(&mut self, piles: &Piles, classes: &[usize]) -> Vec<ThemeId> {
        let count = classes.iter().max().map_or(0, |last| last + 1);
        let mut ids: Vec<Option<ThemeId>> = vec![None; count];
        for (pile, (theme, form)) in &piles.starts {
            let form = form.and_then(|dark| piles.forms.get(&(*theme, dark)));
            ids[classes[pile.index()]].get_or_insert(form.copied().unwrap_or(*theme));
        }
        let mut whole: BTreeMap<Givers, Vec<ThemeId>> = BTreeMap::new();
        let mut said: Vec<ThemeId> = piles.laid.keys().map(|(_, said)| said.0).collect();
        said.sort_unstable();
        said.dedup();
        for id in said.into_iter().chain(self.themes.infos.indices()) {
            let sheets = &piles.chains[id.index()];
            // If it is somewhere as a whole, it is only that one.
            let own = piles.numbers.get(sheets).map(|pile| classes[pile.index()]);
            match own {
                Some(class) => drop(ids[class].get_or_insert(id)),
                None => whole
                    .entry(self.givers(piles, sheets))
                    .or_default()
                    .push(id),
            }
        }
        for (pile, class) in classes.iter().enumerate() {
            if ids[*class].is_some() {
                continue;
            }
            let sheets = &piles.sheets[pile];
            let free = whole.get_mut(&self.givers(piles, sheets));
            let free = free
                .filter(|free| !free.is_empty())
                .map(|free| free.remove(0));
            ids[*class] = Some(match free {
                Some(id) => id,
                None => self.new_pile(piles, sheets.clone()),
            });
        }
        ids.into_iter().flatten().collect()
    }

    fn new_pile(&mut self, piles: &Piles, sheets: Vec<ThemeId>) -> ThemeId {
        let top = sheets[0];
        let of = &self.program.themes[top];
        // No theme can have such a name in a program, so there is one of each.
        let mut number = 2;
        let name = loop {
            let name = format!("{}-{number}", of.name);
            if self
                .program
                .themes
                .iter()
                .all(|theme| theme.name != name.as_str())
            {
                break Symbol::new(&name);
            }
            number += 1;
        };
        let theme = Theme {
            name,
            values: IndexVec::new(),
            spans: IndexVec::new(),
            span: of.span,
        };
        let replaced = replaced_in(piles, &sheets);
        let info = ThemeInfo {
            item: None,
            module: self.themes.infos[top].module,
            base: Some(top),
            tokens: Map::default(),
            values: Map::default(),
            is_dark: None,
            funcs: self.themes.infos[top].funcs.clone(),
            replaced: Arc::new(replaced),
            uses: Vec::new(),
            sheets: sheets.into(),
        };
        self.themes.infos.push(info);
        let id = self.program.themes.push(theme);
        self.program.hidden_themes.push(id);
        id
    }
}

/// The functions of themes in a pile that others of it take the place of. Only a theme that extends another one can replace its functions.
fn replaced_in(piles: &Piles, sheets: &[ThemeId]) -> Map<FuncId, FuncId> {
    let mut tops: Map<FuncId, FuncId> = Map::default();
    let mut replaced = Map::default();
    for (func, first) in sheets
        .iter()
        .flat_map(|sheet| &piles.families[sheet.index()])
    {
        let top = *tops.entry(*first).or_insert(*func);
        if top != *func {
            replaced.insert(*func, top);
        }
    }
    replaced
}

/// A theme that is in force somewhere in a program with parts that have themes of their own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reached {
    pub theme: ThemeId,
    /// The one that a `theme:` names there. `None` for that of a window.
    pub from: Option<ThemeId>,
    /// Only tests and explorations show it.
    pub is_of_test: bool,
}

/// Whether some view has a theme of its own.
fn has_parts(program: &mosaic_ir::Program) -> bool {
    struct Parts(bool);
    impl Visitor for Parts {
        fn attr(&mut self, attr: &Attr) {
            self.0 |= attr.prop == PropId::Theme;
            read::walk_code(self, &attr.value);
        }
    }
    let mut parts = Parts(false);
    read::walk_program(&mut parts, program);
    parts.0
}
