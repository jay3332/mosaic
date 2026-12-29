//! Writing a whole program.

use std::collections::{BTreeMap, BTreeSet};

use super::expr::{Changing, Flag, Gives, Route};
use super::known::{Facts, Known};
use super::places::{Base, DEPOT, Home, Kind, Place, Refined, SAFE, Var, read};
use super::{Ask, Ways, Written};
use crate::rng::Rng;

/// A value whose condition is tested, and for which its type is asked.
#[derive(Clone, Debug)]
pub(super) struct Focus {
    pub place: Place,
    /// Its refinement type, as a position in [`Writer::types`].
    pub ty: usize,
    /// If it is a name for another value: which, and how often that had changed then.
    pub name_of: Option<(usize, u32)>,
    /// Whether the expression that gave the name has changed the other value after it was read, so that they are two different ones.
    pub is_old: bool,
}

/// What can be written at one point of the program.
#[derive(Clone, Debug)]
pub(super) struct Here {
    /// In a loop: the only variable that may change, or none.
    pub may_change: Option<Option<usize>>,
    /// The only way in which something may change, if a loop or a `defer` around this has chosen one.
    pub route: Option<Route>,
    /// Whether nothing can change, because this is in a lambda without effects.
    pub is_pure: bool,
    /// Whether this is in a lambda, which can't change the variables of the function.
    pub is_lambda: bool,
    pub is_async: bool,
    pub can_leave: bool,
    /// How many loops are around it in the same function.
    pub loops: u32,
    /// In a `defer`: how many of the values are from around it.
    pub outside: usize,
    /// The statement that leaves the function.
    pub leave: String,
}

/// A value for which its type is asked.
#[derive(Clone, Debug)]
pub(super) struct Asked {
    doubt: Option<Ways>,
    /// The variables that it depends on, and the number of the whole expression around it.
    pub vars: Vec<usize>,
    pub whole: u32,
    pub is_early: bool,
}

/// Where the states are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Layout {
    /// In the component or service that has the code.
    Own,
    /// In a service that the component uses. Only its functions change them.
    Depot,
    /// In the owner of the component, which has properties bound to them. Its events change them.
    Owner,
}

/// Writes one program.
pub(super) struct Writer {
    pub rng: Rng,
    pub seed: u64,
    pub ways: Ways,
    /// Where the function is that has all the code.
    pub home: Home,
    pub layout: Layout,
    pub here: Here,
    pub vars: Vec<Var>,
    pub types: Vec<Refined>,
    pub foci: Vec<Focus>,
    pub facts: Facts,
    pub flags: Vec<Flag>,
    /// The names of functions, computed values and conditions, with the variables that they read.
    pub readers: Vec<(String, Vec<usize>)>,
    /// How many calls may have changed any state or field.
    pub calls: u32,
    pub tests: u32,
    /// The last test before a loop or quantifier in which the checker may see a call that changes something, though there is none. It ends
    /// what is known about states, also for what follows.
    pub ended: u32,
    /// The expression around each expression, and the one that is written now.
    pub parents: Vec<u32>,
    pub expression: u32,
    /// How many expressions that aren't a part of another there are so far.
    pub whole: u32,
    /// How many conditions are around what is written now.
    pub conditions: u32,
    /// How many values may still be asked for that are doubtful, and how many statements may come.
    pub doubts: u32,
    pub left: u32,
    /// What the `defer`s of the block change at its end.
    pub deferred: Vec<(usize, Ways)>,
    /// Variables whose names stand for something else here.
    pub shadows: Vec<usize>,
    /// The type of the function's result, if that is one of the refinement types.
    pub returns: Option<usize>,
    // What is declared around the function because something uses it.
    pub changers: BTreeSet<(Kind, Gives)>,
    pub setters: BTreeMap<(usize, Gives, bool), Changing>,
    /// The variables that a function without parameters and result changes.
    pub clears: BTreeSet<usize>,
    pub boxes: BTreeSet<usize>,
    pub kept: BTreeSet<usize>,
    pub grows: bool,
    /// The types for which a generic function looks at the count of a list, and whether it calls a function in between.
    pub generals: BTreeSet<(usize, bool)>,
    needed: BTreeSet<usize>,
    declared: String,
    pub members: String,
    pub asks: Vec<Asked>,
    names: u32,
    pub indent: usize,
    pub top: usize,
    /// The first lines of the function, which are written at any time.
    heads: String,
    lines: String,
}

/// Declarations that are only there if their name is.
const SHARED: &[(&str, &str)] = &[
    ("Inner", "struct Inner { level: int }\n"),
    (
        "Stock",
        "struct Stock {\n  left: int\n  rows: List<int>\n  part: float\n  sign: char\n  inner: Inner\n  func size() -> int = left\n}\n",
    ),
    (
        "Safe",
        "type Digit = int where self in 0..9\ntype Share = float where self in 0.0..1.0\ntype Small = char where self in 'a'..'z'\nstruct Safe { one: Digit, all: List<Share>, map: Map<string, Small> }\n",
    ),
    (
        "Way",
        "enum Way {\n  case one(int)\n  case two(int, int)\n}\n",
    ),
    (
        "tab(",
        "struct Tab { name: string, act: () -> void }\nfunc tab(n: int) -> Tab = Tab(\"$n\", () => {})\n",
    ),
    (
        "tabs_of(",
        "func tabs_of(n: int) -> List<Tab> = List.filled(max(n, 0), tab(1))\n",
    ),
    (
        "word(",
        "func word(n: int) -> string = \"x\".repeated(max(n, 0))\n",
    ),
    ("wide(", "func wide(n: int) -> px = 1px * n\n"),
    ("long(", "func long(n: int) -> Duration = 1ms * n\n"),
    (
        "thin(",
        "func thin(n: int) -> float32 = (float(n) * 0.5).to_float32()\n",
    ),
    (
        "byte(",
        "func byte(n: int) -> uint8 = uint8.from(n) ?? 200\n",
    ),
    ("big(", "func big(n: int) -> int64 = int64(n)\n"),
    (
        "count_of(",
        "func count_of<T>(xs: List<T>) -> int = xs.count\n",
    ),
    (
        "some(",
        "func some(n: int) -> int? = if n > 0 { n } else { none }\n",
    ),
    ("real(", "func real(n: int) -> float = float(n) * 0.5\n"),
    (
        "letter(",
        "func letter(n: int) -> char = if n in 0..9 { 'c' } else { 'Z' }\n",
    ),
    ("twice(", "func twice(n: int) -> int = n * 2\n"),
    (
        "run(",
        "func run(act: () -> void) -> int needs { } { act(); return 1 }\n",
    ),
    (
        "runs(",
        "func runs(act: () -> void) -> bool needs { } { act(); return true }\n",
    ),
    (
        "ran(",
        "func ran(act: () -> void) -> int? needs { } { act(); return none }\n",
    ),
    (
        "Acts(",
        "struct Acts {\n  act: () -> void\n  func done() -> int needs { } { act(); return 1 }\n}\ntrait Does { func does() -> int needs { } }\nextend Acts: Does { func does() -> int needs { } { act(); return 1 } }\n",
    ),
    (
        "doing(",
        "func doing<D: Does>(it: D) -> int needs { } = it.does()\n",
    ),
    (
        "Leaves(",
        "component Leaves {\n  property act: () -> void\n  mount { defer act() }\n  Text(\"\")\n}\n",
    ),
    (
        "Loads(",
        "component Loads {\n  event started()\n  async computed it = load()\n  async func load() -> int { started(); return 1 }\n  Text(\"\")\n}\n",
    ),
    (
        "Runs(",
        "component Runs {\n  event ready()\n  mount { ready() }\n  Text(\"\")\n}\n",
    ),
    (
        "shop",
        "service shop {\n  func sell(act: () -> void) -> int { act(); return 1 }\n  func sells(act: () -> void) -> bool { act(); return true }\n  func sold(act: () -> void) -> int? { act(); return none }\n}\n",
    ),
];

/// Marks where a value is that is asked for: this and its number before it, and the last one behind it.
const FIRST: u32 = 0xE000;
const BEHIND: char = '\u{F8FF}';

pub(super) fn program(seed: u64, ways: Ways) -> Written {
    let mut rng = Rng::new(seed);
    let home = match rng.weighted([3, 2, 7]) {
        0 => Home::Local,
        1 => Home::Field,
        _ => Home::State,
    };
    let layout = match rng.weighted([4, 2, 1]) {
        1 if home == Home::State => Layout::Depot,
        2 if home == Home::State => Layout::Owner,
        _ => Layout::Own,
    };
    let is_async = home == Home::State && rng.chance(60);
    let mut writer = Writer {
        here: Here {
            may_change: None,
            route: None,
            is_pure: false,
            is_lambda: false,
            is_async,
            can_leave: true,
            loops: 0,
            outside: 0,
            leave: "return 0".to_string(),
        },
        seed,
        ways,
        home,
        layout,
        vars: Vec::new(),
        types: Vec::new(),
        foci: Vec::new(),
        facts: Vec::new(),
        flags: Vec::new(),
        readers: Vec::new(),
        calls: 0,
        tests: 0,
        ended: 0,
        parents: vec![0],
        expression: 0,
        whole: 0,
        conditions: 0,
        doubts: rng.weighted([20, 45, 25, 10]) as u32,
        left: rng.range(3, 12) as u32,
        deferred: Vec::new(),
        shadows: Vec::new(),
        returns: None,
        changers: BTreeSet::new(),
        setters: BTreeMap::new(),
        clears: BTreeSet::new(),
        boxes: BTreeSet::new(),
        kept: BTreeSet::new(),
        grows: false,
        generals: BTreeSet::new(),
        needed: BTreeSet::new(),
        declared: String::new(),
        members: String::new(),
        asks: Vec::new(),
        names: 0,
        indent: if home == Home::Local { 0 } else { 1 },
        top: if home == Home::Local { 1 } else { 2 },
        heads: String::new(),
        lines: String::new(),
        rng,
    };
    writer.declare_variables();
    if writer.home == Home::State {
        // The checker takes properties for something that can change with any state.
        let states = writer.all_at(Home::State);
        for number in ["a", "b"] {
            writer.readers.push((number.to_string(), states.clone()));
        }
    }
    for _ in 0..writer.rng.range(1, 3) {
        writer.add_focus();
    }
    if writer.rng.chance(25) {
        let ty = writer.rng.below(writer.types.len());
        writer.returns = Some(ty);
        writer.here.leave = format!("return {}", writer.types[ty].certain());
    }
    writer.body();
    writer.finished(is_async)
}

impl Writer {
    fn declare_variables(&mut self) {
        let count = self.rng.range(2, 4) as usize;
        let mut kinds: Vec<Kind> = Vec::new();
        for _ in 0..count {
            let kind = match self
                .rng
                .weighted([10, 4, 2, 10, 8, 4, 2, 4, 4, 3, 2, 2, 2, 2, 2])
            {
                0 => Kind::Int,
                1 => Kind::Float,
                2 => Kind::Char,
                3 => Kind::Stock,
                4 => Kind::List,
                5 => Kind::Tuple,
                6 => Kind::Map,
                7 => Kind::Safe,
                8 => Kind::Tabs,
                9 => Kind::Text,
                10 => Kind::Px,
                11 => Kind::Time,
                12 => Kind::Thin,
                13 => Kind::Byte,
                _ => Kind::Big,
            };
            kinds.push(kind);
        }
        if kinds.contains(&Kind::List) && self.rng.chance(50) {
            kinds.push(Kind::Index);
        }
        for (i, kind) in kinds.iter().enumerate() {
            let same = kinds[..i].iter().filter(|other| *other == kind).count();
            let number = if same == 0 {
                String::new()
            } else {
                (same + 1).to_string()
            };
            let home = if self.rng.chance(30) {
                Home::Local
            } else {
                self.home
            };
            let of = if home == Home::State && self.layout == Layout::Depot {
                DEPOT
            } else {
                ""
            };
            self.vars.push(Var {
                name: format!("{of}{}{number}", kind.name()),
                kind: *kind,
                home,
                changes: 0,
            });
        }
        if self.all_at(Home::State).is_empty() {
            self.layout = Layout::Own;
        }
    }

    /// Chooses a value and a refinement type for it.
    fn add_focus(&mut self) {
        let var = self.rng.below(self.vars.len());
        let mut place = read(&mut self.rng, &self.vars, var);
        if place.base == Base::Int && self.rng.chance(20) {
            let text = match self.rng.below(4) {
                0 => format!("twice({})", place.text),
                1 => format!("({} - 3)", place.text),
                2 => format!("({} / 2)", place.text),
                _ => {
                    let ints = self.vars.iter().position(|v| v.kind == Kind::Int);
                    match ints {
                        Some(other) if other != var => {
                            place.vars.push(other);
                            format!("({} - {})", place.text, self.vars[other].name)
                        }
                        _ => format!("({} + 1)", place.text),
                    }
                }
            };
            place = place.read_by(|_| text);
        }
        let mut ty = Refined::random(&mut self.rng, place.base);
        // Some value is in both types, if the place has one of its own.
        while (place.within).is_some_and(|within| !within.iter().any(|n| ty.fits(*n))) {
            ty = Refined::random(&mut self.rng, place.base);
        }
        let homes: Vec<Home> = place.vars.iter().map(|var| self.vars[*var].home).collect();
        let is_own = homes.iter().all(|home| *home == self.home) && self.home != Home::Local;
        let has_state = homes.contains(&Home::State);
        // For the checker, a function value may read any state. Where no variable is one, it isn't seen here when they change.
        let mut states = Vec::new();
        if self.home == Home::State {
            states = self.all_at(Home::State);
        }
        match self.rng.below(100) {
            // A lambda keeps the values that variables have now, but reads states when it is called.
            roll if !states.is_empty() && (roll < 8 || (roll >= 75 && has_state)) => {
                place = self.read_by_value(place, ty.base_type(), is_own);
                place.vars = states;
                place.is_function_value = true;
                place.is_computed = true;
            }
            // If it reads a service or a state with functions, the checker takes each call for one that may change something.
            8..18 if is_own && self.is_read_by_calls(&place) => {
                let name = self.fresh("size");
                let base = ty.base_type();
                let member = format!("  func {name}() -> {base} = {}\n", place.text);
                self.members.push_str(&member);
                place = place.read_by(|_| format!("{name}()"));
                if self.home == Home::State {
                    // For the checker, such a function may read any state.
                    place.vars = self.all_at(Home::State);
                    place.is_computed = true;
                } else {
                    // It mentions the struct as a whole.
                    place.vars = self.all_at(Home::Field);
                }
                self.readers.push((name, place.vars.clone()));
            }
            18..26 if is_own && self.home == Home::State => {
                let name = self.fresh("whole");
                let member = format!("  computed {name} = {}\n", place.text);
                self.members.push_str(&member);
                place = place.read_by(|_| name.clone());
                self.readers.push((name, place.vars.clone()));
            }
            26..36 if place.base == Base::Int => {
                let (name, other) = (format!("pick_{}", self.seed), ty.bad(&mut self.rng));
                if !self.declared.contains(&name) {
                    self.declared.push_str(&format!(
                        "extend int {{ func {name}(x: int) -> int = self }}\nextend int {{ func {name}(y: int) -> int = {other} }}\n"
                    ));
                }
                let twin = format!("{}.{name}(y: 1)", place.text);
                place = place.read_by(|text| format!("{text}.{name}(x: 1)"));
                place.twin = Some(twin);
            }
            _ => {}
        }
        let ty = self.type_of(ty);
        self.foci.push(Focus {
            place,
            ty,
            name_of: None,
            is_old: false,
        });
        let known = match self.is_certain(self.foci.len() - 1) {
            true => self.just_known(Vec::new()),
            false => Known::No,
        };
        self.facts.push(known);
    }

    /// A function value that reads a place, and the call that gives its value.
    fn read_by_value(&mut self, place: Place, ty: &str, is_own: bool) -> Place {
        let states = self.all_at(Home::State);
        let name = self.fresh("read");
        self.readers.push((name.clone(), states.clone()));
        let form = self.rng.weighted([6, 3, 3, 3, 3, 1, 2]);
        let params = if form == 6 { "_: int" } else { "" };
        if is_own && self.is_read_by_calls(&place) && form != 6 && self.rng.chance(25) {
            let size = self.fresh("size");
            self.members
                .push_str(&format!("  func {size}() -> {ty} = {}\n", place.text));
            self.readers.push((size.clone(), states));
            self.head(&format!("let {name} = {size}"));
        } else {
            // A part with a type of its own would give the lambda that type.
            let of = match (place.within, form) {
                (None, _) => String::new(),
                (Some(_), 6) => format!(": (int) -> {ty}"),
                (Some(_), _) => format!(": () -> {ty}"),
            };
            self.head(&format!("let {name}{of} = ({params}) => {}", place.text));
        }
        let word = place.base.word();
        let small = word.to_lowercase();
        if form == 1 {
            self.declare_once(format!(
                "func called_{small}(get: () -> {ty}) -> {ty} = get()\n"
            ));
        }
        let mut held = String::new();
        if matches!(form, 2..6) {
            self.declare_once(format!(
                "struct Held{word} {{\n  get: () -> {ty}\n  func held() -> {ty} = get()\n}}\ntrait Gives{word} {{ func given() -> {ty} }}\nextend Held{word}: Gives{word} {{ func given() -> {ty} = get() }}\nfunc given_{small}<G: Gives{word}>(it: G) -> {ty} = it.given()\n"
            ));
            held = self.fresh("held");
            self.head(&format!("let {held} = Held{word}({name})"));
            let states = self.all_at(Home::State);
            self.readers.push((held.clone(), states));
        }
        let text = match form {
            0 => format!("{name}()"),
            1 => format!("called_{small}({name})"),
            2 => format!("{held}.held()"),
            3 => format!("{held}.given()"),
            4 => format!("given_{small}({held})"),
            5 => format!("{held}.get()"),
            _ => format!("[1].map({name})[0]"),
        };
        let mut place = place.read_by(|_| text);
        place.is_handed_on = form != 0;
        // The library calls it.
        place.is_unsure = form == 6;
        place
    }

    /// Whether a function of the component or struct can read a place without counting as one that may change states.
    fn is_read_by_calls(&self, place: &Place) -> bool {
        let holds_functions = |var: &usize| self.vars[*var].kind == Kind::Tabs;
        self.home != Home::State
            || self.layout != Layout::Depot && !place.vars.iter().any(holds_functions)
    }

    /// Here begins the body of a loop or quantifier. If something in the program holds functions and has a name, the checker takes each
    /// `name.member` of it in there for a call that may change something.
    pub fn begins(&mut self) {
        if self.has_holders() {
            self.ended = self.tests;
        }
    }

    fn has_holders(&self) -> bool {
        self.vars.iter().any(|var| var.kind == Kind::Tabs)
            || self
                .readers
                .iter()
                .any(|(name, _)| name.starts_with("held"))
    }

    /// Whether the place of a value has a type of its own that fits already, so that nothing ends what is known.
    pub fn is_certain(&self, focus: usize) -> bool {
        let Focus { place, ty, .. } = &self.foci[focus];
        let fits = |n: &i64| self.types[*ty].fits(*n);
        place.within.is_some_and(|within| within.iter().all(fits))
    }

    /// All variables that are declared in the same place.
    pub fn all_at(&self, home: Home) -> Vec<usize> {
        let vars = 0..self.vars.len();
        vars.filter(|var| self.vars[*var].home == home).collect()
    }

    /// The position of a refinement type, which is declared if it is a new one.
    pub fn type_of(&mut self, ty: Refined) -> usize {
        let at = self.types.iter().position(|other| *other == ty);
        at.unwrap_or_else(|| {
            self.types.push(ty);
            self.types.len() - 1
        })
    }

    pub fn type_name(&self, ty: usize) -> String {
        format!("T{ty}")
    }

    /// What is known about a value whose condition holds without a test, as long as nothing changes these variables.
    pub fn just_known(&mut self, vars: Vec<usize>) -> Known {
        self.tests += 1;
        Known::Yes {
            test: self.tests,
            expression: 0,
            vars,
        }
    }

    /// A name that nothing has yet.
    pub fn fresh(&mut self, start: &str) -> String {
        self.names += 1;
        format!("{start}{}", self.names)
    }

    /// Writes a line of the function.
    pub fn line(&mut self, text: &str) {
        self.lines.push_str(&"  ".repeat(self.indent));
        self.lines.push_str(text);
        self.lines.push('\n');
    }

    /// Writes a line at the begin of the function.
    pub fn head(&mut self, text: &str) {
        let indent = "  ".repeat(self.top);
        self.heads.push_str(&format!("{indent}{text}\n"));
    }

    /// Declares something beside the function.
    pub fn declare(&mut self, text: String) {
        self.declared.push_str(&text);
    }

    /// The same for something that several places need.
    pub fn declare_once(&mut self, text: String) {
        if !self.declared.contains(&text) {
            self.declare(text);
        }
    }

    /// The function that takes a value of this type.
    pub fn needing(&mut self, ty: usize) -> String {
        self.needed.insert(ty);
        format!("need{ty}")
    }

    /// The text with marks for where its value is.
    pub fn marked(&mut self, text: &str, vars: Vec<usize>, doubt: Option<Ways>) -> String {
        let mark = char::from_u32(FIRST + self.asks.len() as u32).unwrap_or(BEHIND);
        self.asks.push(Asked {
            doubt,
            vars,
            whole: self.whole,
            is_early: false,
        });
        format!("{mark}{text}{BEHIND}")
    }

    /// The function that all values of a kind have for this program. Extensions are seen in all files, so its name has the seed.
    pub fn changer(&self, kind: Kind, gives: Gives) -> String {
        let kind = if kind == Kind::Index { "at_" } else { "" };
        format!("{}_{kind}{}", gives.function().0, self.seed)
    }

    /// Whether the text must not show what changes.
    pub fn is_hiding(&self) -> bool {
        self.here.route.is_some_and(|route| route != Route::Direct)
    }

    /// Whether a variable is a state of somebody else, so that only calls can change it.
    pub fn is_told(&self, var: usize) -> bool {
        self.layout != Layout::Own && self.vars[var].home == Home::State
    }

    pub fn is_in_depot(&self, var: usize) -> bool {
        self.layout == Layout::Depot && self.is_told(var)
    }

    /// A statement that gives a variable a value.
    pub fn setting(&self, var: usize, value: &str) -> String {
        let (name, plain) = (&self.vars[var].name, self.vars[var].plain());
        match self.layout {
            Layout::Depot if self.is_told(var) => format!("{DEPOT}set_{plain}({value})"),
            Layout::Owner if self.is_told(var) => format!("{plain}_change({value})"),
            _ => format!("{name} = {value}"),
        }
    }

    /// The same with a value for which something doesn't hold any more.
    pub fn spoiling(&mut self, var: usize) -> String {
        let value = self.spoil(self.vars[var].kind);
        self.setting(var, &value)
    }

    /// The function without parameters and result that spoils a variable. In front of a service it is one of the module.
    pub fn clearing(&mut self, var: usize) -> String {
        self.clears.insert(var);
        let start = if self.is_in_depot(var) {
            "zap"
        } else {
            "clear"
        };
        format!("{start}_{}", self.vars[var].plain())
    }

    /// Whether a variable may be changed here.
    pub fn is_changeable(&self, var: usize) -> bool {
        let home = self.vars[var].home;
        !self.here.is_pure
            && !self.shadows.contains(&var)
            && self.here.may_change.is_none_or(|may| may == Some(var))
            && (home == Home::State || (!self.here.is_lambda && !self.is_hiding()))
    }

    /// A variable to change, most often one about which something is known.
    pub fn changeable(&mut self) -> Option<usize> {
        let all: Vec<usize> = (0..self.vars.len())
            .filter(|var| self.is_changeable(*var))
            .collect();
        let is_known = |var: &&usize| {
            let mut both = self.foci.iter().zip(&self.facts);
            both.any(|(focus, known)| {
                matches!(known, Known::Yes { .. }) && focus.place.vars.contains(var)
            })
        };
        let known: Vec<usize> = all.iter().filter(is_known).copied().collect();
        let from = if !known.is_empty() && self.rng.chance(80) {
            known
        } else {
            all
        };
        (!from.is_empty()).then(|| *self.rng.pick(&from))
    }

    /// A value for a variable of a kind for which something doesn't hold any more.
    pub fn spoil(&mut self, kind: Kind) -> String {
        let of_kind = |focus: &&Focus| {
            let mut vars = focus.place.vars.iter();
            vars.any(|var| self.vars[*var].kind == kind)
        };
        let types: Vec<Refined> = (self.foci.iter().filter(of_kind))
            .map(|focus| self.types[focus.ty])
            .collect();
        let rng = &mut self.rng;
        let number = |rng: &mut Rng| {
            let ints = types
                .iter()
                .filter(|ty| ty.base == Base::Int || ty.base == Base::Stock);
            let ints: Vec<Refined> = ints.copied().collect();
            if ints.is_empty() || rng.chance(20) {
                *rng.pick(&[100, -100, 0])
            } else {
                rng.pick(&ints).bad(rng)
            }
        };
        let of = |rng: &mut Rng, base: Base, other: &str| {
            let ty = types.iter().find(|ty| ty.base == base);
            ty.map_or(other.to_string(), |ty| ty.literal(ty.bad(rng)))
        };
        match kind {
            Kind::Int => number(rng).to_string(),
            Kind::Index => rng.below(3).to_string(),
            Kind::Float => of(rng, Base::Float, "50.0"),
            Kind::Char => of(rng, Base::Char, "'Z'"),
            Kind::Stock => {
                let first = if rng.chance(50) {
                    rng.below(2) as i64
                } else {
                    number(rng)
                };
                let [left, item, level] = [(); 3].map(|()| number(rng));
                let part = of(rng, Base::Float, "50.0");
                let sign = of(rng, Base::Char, "'Z'");
                format!("Stock({left}, [{first}, {item}], {part}, {sign}, Inner({level}))")
            }
            Kind::List => {
                let first = if rng.chance(50) {
                    rng.below(2) as i64
                } else {
                    number(rng)
                };
                let mut items = vec![first];
                items.extend((0..rng.below(4)).map(|_| number(rng)));
                if rng.chance(20) {
                    items.clear();
                }
                let items: Vec<String> = items.iter().map(i64::to_string).collect();
                format!("[{}]", items.join(", "))
            }
            Kind::Px => of(rng, Base::Px, "50px"),
            Kind::Time => of(rng, Base::Time, "50ms"),
            Kind::Thin => of(rng, Base::Thin, "50.0"),
            Kind::Byte => of(rng, Base::Byte, "200"),
            Kind::Big => of(rng, Base::Big, "100"),
            Kind::Tabs | Kind::Text => {
                let n = if types.is_empty() || rng.chance(20) {
                    *rng.pick(&[0, 12])
                } else {
                    rng.pick(&types).bad(rng).min(12)
                };
                Refined {
                    base: match kind {
                        Kind::Tabs => Base::Tabs,
                        _ => Base::Text,
                    },
                    first: None,
                    last: None,
                    is_in_two: false,
                }
                .value(n)
            }
            Kind::Tuple => format!("({}, {})", number(rng), of(rng, Base::Float, "50.0")),
            Kind::Safe => {
                let [one, all, map] = SAFE.map(|(_, base, [first, last])| {
                    let ty = types.iter().find(|ty| ty.base == base);
                    let n = ty.map_or(first, |ty| ty.bad(rng).clamp(first, last));
                    base.literal(n)
                });
                format!("Safe({one}, [{all}], [\"a\": {map}])")
            }
            Kind::Map if rng.chance(50) => "[:]".to_string(),
            Kind::Map => format!("[\"a\": {}]", number(rng)),
        }
    }

    /// Puts everything together.
    fn finished(mut self, is_async: bool) -> Written {
        let mut text = String::new();
        for (i, ty) in self.types.iter().enumerate() {
            text.push_str(&ty.declared(&self.type_name(i)));
        }
        let home = self.at_home(is_async);
        for ty in &self.needed {
            text.push_str(&format!("func need{ty}(it: T{ty}) -> int = 1\n"));
        }
        for ty in &self.boxes {
            text.push_str(&format!("struct Box{ty} {{ other: int, part: T{ty} }}\n"));
        }
        for (kind, gives) in self.changers.clone() {
            let value = match kind {
                Kind::Index => "(self + 1) % 3".to_string(),
                _ => self.spoil(kind),
            };
            let (_, result, end) = gives.function();
            text.push_str(&format!(
                "extend {} {{ mutating func {}() -> {result} {{ self = {value}; {end} }} }}\n",
                kind.type_name(),
                self.changer(kind, gives),
            ));
        }
        if self.grows {
            let seed = self.seed;
            text.push_str(&format!(
                "trait Grow{seed} {{ func grown_{seed}() -> Self }}\nextend int: Grow{seed} {{ func grown_{seed}() -> int = 50 - self * 100 }}\n"
            ));
        }
        text.push_str(&self.declared);
        text.push_str(&home);
        let mut shared = String::new();
        for (name, declaration) in SHARED.iter().rev() {
            if text.contains(name) || shared.contains(name) {
                shared.insert_str(0, declaration);
            }
        }
        self.unmarked(&(shared + &text))
    }

    /// The function with what is around it, and the tests.
    fn at_home(&mut self, is_async: bool) -> String {
        let result = match self.returns {
            Some(ty) => self.type_name(ty),
            None => "int".to_string(),
        };
        let is_service =
            self.home == Home::State && self.layout == Layout::Own && self.rng.chance(35);
        let views = if self.home == Home::State && !is_service {
            self.views()
        } else {
            String::new()
        };
        let root = if views.is_empty() {
            "  Text(\"\")\n".to_string()
        } else {
            format!("  Column {{\n{views}    Text(\"\")\n  }}\n")
        };
        let (mut outer, mut inner) = (String::new(), String::new());
        // What the service or the owner has, and the functions of the module.
        let (mut depot, mut above, mut beside) = (String::new(), String::new(), String::new());
        let mut binds = vec!["a: a".to_string(), "b: b".to_string()];
        let mut starts = Vec::new();
        for (at, var) in self.vars.clone().iter().enumerate() {
            let (name, ty) = (var.plain(), var.kind.type_name());
            let numbers = *self.rng.pick(&[["a", "b"], ["b", "a"]]);
            let start = var.kind.start(&mut self.rng, numbers);
            let indent = "  ".repeat(self.top);
            match var.home {
                Home::Local => inner.push_str(&format!("{indent}var {name}: {ty} = {start}\n")),
                Home::Field => {
                    outer.push_str(&format!("  {name}: {ty}\n"));
                    starts.push(start);
                }
                Home::State if is_service => {
                    // A service doesn't know the two numbers when it begins.
                    let first = var.kind.start(&mut self.rng, ["1", "2"]);
                    outer.push_str(&format!("  state {name}: {ty} = {first}\n"));
                    inner.push_str(&format!("{indent}{name} = {start}\n"));
                }
                Home::State if self.layout == Layout::Depot => {
                    let first = var.kind.start(&mut self.rng, ["1", "2"]);
                    depot.push_str(&format!(
                        "  state {name}: {ty} = {first}\n  func set_{name}(to: {ty}) {{ {name} = to }}\n"
                    ));
                    inner.push_str(&format!("{indent}{}\n", self.setting(at, &start)));
                }
                Home::State if self.layout == Layout::Owner => {
                    outer.push_str(&format!(
                        "  property {name}: {ty}\n  event {name}_change({name}: {ty})\n"
                    ));
                    above.push_str(&format!("  state {name}: {ty} = {start}\n"));
                    binds.push(format!("{name}: bind {name}"));
                }
                Home::State => outer.push_str(&format!("  state {name}: {ty} = {start}\n")),
            }
        }
        for ty in &self.kept {
            let good = self.types[*ty].certain();
            match self.home {
                Home::State => outer.push_str(&format!("  state kept{ty}: T{ty} = {good}\n")),
                _ => inner.push_str(&format!(
                    "{}var kept{ty}: T{ty} = {good}\n",
                    "  ".repeat(self.top)
                )),
            }
        }
        outer.push_str(&self.members);
        for ((var, gives, is_later), changing) in self.setters.clone() {
            let (function, result, end) = gives.function();
            let set = match changing {
                Changing::Plain => self.spoiling(var),
                Changing::Called => format!("{}()", self.clearing(var)),
                Changing::Lambda => {
                    format!("let act = () => {{ {} }}; act()", self.spoiling(var))
                }
                Changing::Named => format!("let act = {}; act()", self.clearing(var)),
                Changing::Handed => format!("let _ = run({})", self.clearing(var)),
            };
            let wait = "await clock.sleep(1ms)";
            let (start, later, body) = match (self.vars[var].home, is_later) {
                (Home::Field, _) => ("mutating ", "", set),
                // A property has its new value only when the views were updated.
                (_, true) if self.layout == Layout::Owner => {
                    ("async ", "_later", format!("{set}; {wait}"))
                }
                (_, true) => ("async ", "_later", format!("{wait}; {set}")),
                _ => ("", "", set),
            };
            let name = self.vars[var].plain();
            outer.push_str(&format!(
                "  {start}func {function}_{name}{later}() -> {result} {{ {body}; {end} }}\n"
            ));
        }
        for var in self.clears.clone() {
            let (name, set) = (self.clearing(var), self.spoiling(var));
            if self.is_in_depot(var) {
                beside.push_str(&format!("func {name}() needs {{ depot }} {{ {set} }}\n"));
            } else {
                outer.push_str(&format!("  func {name}() {{ {set} }}\n"));
            }
        }
        let lines = format!("{}{}", self.heads, self.lines);
        let (start, call) = if is_async {
            ("async ", "await ")
        } else {
            ("", "")
        };
        let end = format!("{}{}\n", "  ".repeat(self.top), self.here.leave);
        let inputs: Vec<(i64, i64)> = (0..6).map(|_| self.inputs()).collect();
        let mut text = match self.home {
            Home::Local => {
                format!("func work(a: int, b: int) -> {result} {{\n{inner}{lines}{end}}}\n")
            }
            Home::Field => format!(
                "struct Home {{\n{outer}  mutating func work(a: int, b: int) -> {result} {{\n{inner}{lines}{end}  }}\n}}\n"
            ),
            Home::State if is_service => format!(
                "service store {{\n  consume clock, shop\n{outer}  {start}func work(a: int, b: int) -> {result} {{\n{inner}{lines}{end}  }}\n}}\n\
                 component App {{\n  property a: int\n  property b: int\n  consume store\n  mount {{ let _ = {call}store.work(a, b) }}\n  Text(\"\")\n}}\n"
            ),
            Home::State => {
                let (name, used) = match self.layout {
                    Layout::Own => ("App", ""),
                    Layout::Depot => ("App", ", depot"),
                    Layout::Owner => ("Part", ""),
                };
                let part = format!(
                    "component {name} {{\n  property a: int\n  property b: int\n  consume clock, shop{used}\n{outer}  {start}func work() -> {result} {{\n{inner}{lines}{end}  }}\n  mount {{ let _ = {call}work() }}\n{root}}}\n"
                );
                match self.layout {
                    Layout::Own => part,
                    Layout::Depot => format!("service depot {{\n{depot}}}\n{beside}{part}"),
                    Layout::Owner => format!(
                        "{part}component App {{\n  property a: int\n  property b: int\n{above}  Part({})\n}}\n",
                        binds.join(", ")
                    ),
                }
            }
        };
        for (i, (a, b)) in inputs.into_iter().enumerate() {
            let run = match self.home {
                Home::Local => format!("let _ = work({a}, {b})"),
                Home::Field => format!(
                    "let (a, b) = ({a}, {b})\n  var home = Home({})\n  let _ = home.work(a, b)",
                    starts.join(", ")
                ),
                Home::State => format!(
                    "let clock = TestClock()\n  let _ = render App(a: {a}, b: {b}) with {{ clock }}\n  clock.advance(1s)"
                ),
            };
            text.push_str(&format!("test \"{i}\" {{\n  {run}\n}}\n"));
        }
        text
    }

    /// Two numbers for a run of the program, most of which fit the types.
    fn inputs(&mut self) -> (i64, i64) {
        let mut number = || {
            let is_number = |ty: &&Refined| !matches!(ty.base, Base::Char | Base::List);
            let numbers = self.types.iter().filter(is_number);
            let numbers: Vec<Refined> = numbers.copied().collect();
            let rng = &mut self.rng;
            match rng.below(5) {
                0..3 if !numbers.is_empty() => rng.pick(&numbers).good(rng),
                3 if !numbers.is_empty() => rng.pick(&numbers).bad(rng),
                _ => rng.range(0, 12),
            }
        };
        (number(), number())
    }

    /// Takes the marks out of the text.
    fn unmarked(&self, marked: &str) -> Written {
        let (mut text, mut asks) = (String::new(), Vec::new());
        let mut open: Vec<(usize, &Asked)> = Vec::new();
        for c in marked.chars() {
            let number = u32::from(c).wrapping_sub(FIRST) as usize;
            if c == BEHIND {
                if let Some((start, asked)) = open.pop() {
                    let Asked {
                        doubt, is_early, ..
                    } = *asked;
                    asks.push(Ask {
                        at: start..text.len(),
                        doubt,
                        is_early,
                    });
                }
            } else if let Some(asked) = self.asks.get(number) {
                open.push((text.len(), asked));
            } else {
                text.push(c);
            }
        }
        asks.sort_by_key(|ask| ask.at.start);
        Written { text, asks }
    }
}
