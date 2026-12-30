//! Writing right programs.
//!
//! The generator goes from types to expressions: it is asked for an expression of a type, and picks
//! one of many ways to make one. [`own`] says where the compiler would find another type or none,
//! and there a type is written. `main` is written one statement after the other, and each is run at
//! once, so that most programs go on to their end.

pub mod belong;
pub mod calls;
pub mod containers;
pub mod declare;
pub mod entries;
pub mod expr;
pub mod going;
pub mod items;
pub mod lent;
pub mod library;
pub mod many;
pub mod named;
pub mod nested;
pub mod own;
pub mod parts;
pub mod patterns;
pub mod scenery;
pub mod stmt;
pub mod system;
pub mod types;
pub mod ui;

use crate::ast::*;
use crate::machine::End;
use crate::rng::Rng;
use crate::ui::*;

/// How large programs are, and what is in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// How many declarations and statements: 1 is a few lines, 4 about two hundred.
    pub size: u32,
    /// How deep expressions are.
    pub depth: u32,
    /// In how many of 100 programs a kind of feature is there at all. Together, the features make
    /// more trouble than alone, so this is high; it isn't 100, because a feature that is always
    /// there hides others behind its mistakes.
    pub mixing: u32,
    /// In how many of 100 programs the code may stop.
    pub stops: u32,
    /// Which features may be there.
    pub allowed: Features,
    /// Whether programs may print how large views are and where. Some backends don't know.
    pub measures: bool,
    /// Whether every program has an optional of an optional, instead of none.
    pub nested: bool,
    /// Whether the test of a program with an interface says everything about each view after each step, for parts that show them.
    pub watched: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            size: 1,
            depth: 3,
            mixing: 75,
            stops: 15,
            allowed: Features::all(),
            measures: true,
            nested: false,
            watched: false,
        }
    }
}

macro_rules! features {
    ($($(#[$doc:meta])* $name:ident),* $(,)?) => {
        /// What a program may contain.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Features { $($(#[$doc])* pub $name: bool),* }

        impl Features {
            /// Everything.
            pub fn all() -> Self {
                Self { $($name: true),* }
            }

            /// Only what every program needs.
            pub fn none() -> Self {
                Self { $($name: false),* }
            }

            /// Some of these, each with this chance.
            pub fn some(self, rng: &mut Rng, percent: u32) -> Self {
                Self { $($name: rng.chance(percent) && self.$name),* }
            }

            /// Switches one on or off by its name. Says whether there is one.
            pub fn set(&mut self, name: &str, on: bool) -> bool {
                match name {
                    $(stringify!($name) => self.$name = on,)*
                    _ => return false,
                }
                true
            }

            /// The names of all features.
            pub const NAMES: &[&str] = &[$(stringify!($name)),*];
        }
    };
}

features! {
    /// Integers of other sizes than `int`.
    sizes,
    /// `float` and `float32`.
    floats,
    /// Dimensions and byte sizes.
    dimensions,
    /// Texts with more than plain letters.
    unicode,
    /// Optionals.
    optionals,
    /// Tuples.
    tuples,
    /// Sets and maps.
    keyed,
    /// Structs.
    structs,
    /// Enums.
    enums,
    /// Type parameters.
    generics,
    /// Traits.
    traits,
    /// Traits with types and constants, traits above traits, and generic code that uses them. They bring their own structs.
    members,
    /// Refinement types.
    refinements,
    /// Lambdas and the functions that take them.
    lambdas,
    /// `match`.
    matches,
    /// `defer`.
    defers,
    /// Functions that call themselves.
    recursion,
    /// JSON as a value in expressions. Lists and other values without a text of their own are
    /// always printed as JSON.
    json,
    /// `Result` and postfix `?`.
    results,
    /// Numbers at the ends of their range.
    limits,
    /// Colors.
    colors,
    /// Quantifiers.
    quantifiers,
    /// Parts of lists, `xs[a..<b]`, also as places.
    parts,
    /// `mutating` parameters.
    lent,
    /// The functions that show the order of steps belong to a service that counts them, instead of
    /// being plain ones.
    counting,
    /// Contexts.
    contexts,
    /// Services other than the one that counts.
    services,
    /// Tasks, and `async computed`.
    tasks,
    /// Work in the background.
    works,
    /// Views in slots.
    slots,
    /// Text fields and checkboxes with `bind`.
    bindings,
    /// `watch`.
    watches,
    /// Handlers for keys, with conditions.
    keys,
    /// Styles, themes, motion and layers. Nothing that is printed depends on them.
    looks,
    /// Layout, themes, layers, focus, commands, gestures, dropping and more whose behavior isn't predicted here. Four
    /// of ten programs with an interface have some, and the parts of Mosaic are compared with each
    /// other for them.
    scenes,
}

/// What a test says after each step about what is on the screen, besides what its script prints.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Watch {
    /// Nothing.
    #[default]
    Nothing,
    /// What each view says, where it is, and how it is painted. At the start and at the end, all pixels.
    Views,
    /// The same, while motion takes time and some passes after each step. Nobody has predicted that.
    Moving,
}

/// A program with everything that is known about it.
#[derive(Clone, Debug)]
pub struct Case {
    /// The program.
    pub program: Program,
    /// The component that is shown.
    pub app: usize,
    /// The function that does everything, in a program without an interface.
    pub main: Option<usize>,
    /// What the test does with it.
    pub script: Vec<Action>,
    /// What it prints and how it ends, if that can be known without running it.
    pub expected: Option<(Vec<String>, End)>,
    /// What the test says besides. That isn't in `expected`.
    pub watch: Watch,
}

/// The program of a seed: every other one has an interface.
pub fn any(seed: u64, settings: Settings) -> Case {
    if seed.is_multiple_of(2) {
        pure(seed, settings)
    } else {
        interface(seed, settings)
    }
}

impl Case {
    /// The text of the program with its test.
    pub fn source(&self) -> String {
        crate::print::case(self)
    }

    /// Finds out again what the program does.
    pub fn predict(&mut self) {
        self.expected = match self.watch {
            Watch::Moving => None,
            Watch::Nothing | Watch::Views => prediction(&self.program, self.app, &self.script),
        };
    }
}

/// What a program does, if this crate can know it.
pub fn prediction(program: &Program, app: usize, script: &[Action]) -> Option<(Vec<String>, End)> {
    let (lines, end) = crate::machine::run(program, app, script, 500_000);
    (end != End::Unknown).then_some((lines, end))
}

/// A name that code can use.
#[derive(Clone, Debug)]
pub(crate) struct Local {
    pub id: Id,
    pub ty: Type,
    /// Whether it can be assigned to.
    pub is_var: bool,
    /// A function that is known to be pure, or not a function.
    pub is_member: bool,
}

/// The parts that count the order of effects.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Trace {
    /// The service that they belong to, or nothing if they are functions of the module.
    pub part: Option<usize>,
    /// `at(n: int) -> int`.
    pub at: usize,
    /// `yes(n: int) -> bool`.
    pub yes: usize,
    /// `note(text: string)`.
    pub note: usize,
}

/// Writes one program.
pub struct Gen {
    pub(crate) rng: Rng,
    pub(crate) p: Program,
    pub(crate) set: Settings,
    pub(crate) has: Features,
    /// Names in scope, by block.
    pub(crate) scopes: Vec<Vec<Local>>,
    /// Names that a `match` around is about. Behind the arm for `none`, such a name isn't an optional any more.
    pub(crate) matched: Vec<Id>,
    /// Constants of the module.
    pub(crate) consts: Vec<(Id, Type)>,
    /// Functions of the module that can be called.
    pub(crate) callable: Vec<usize>,
    /// Those that change some of their parameters, which only statements call.
    pub(crate) lending: Vec<usize>,
    pub(crate) trace: Option<Trace>,
    /// Whether the code may call what prints.
    pub(crate) effects: bool,
    /// The result of the function around the code, if it can be left with postfix `?`.
    pub(crate) result: Option<Type>,
    /// Loops around the code in the same function.
    pub(crate) loops: u32,
    /// Lambdas around the code.
    pub(crate) lambdas: u32,
    /// The component or service around the code.
    pub(crate) around: Option<parts::Around>,
    /// Contexts, services, implementations with what they stand in for, and components, by their
    /// parts.
    pub(crate) contexts: Vec<usize>,
    pub(crate) services: Vec<usize>,
    pub(crate) implementations: Vec<(usize, usize)>,
    pub(crate) components: Vec<usize>,
    /// The types of all cells of components and services.
    pub(crate) cell_types: Vec<(Id, Type)>,
    /// States that a `provide` around the views gives as they are.
    pub(crate) provided: Vec<Place>,
    pub(crate) used_names: std::collections::HashSet<String>,
    /// The function `same<T>(value: T) -> T`, once it is needed.
    pub(crate) same: Option<usize>,
    /// Traits with types or constants.
    pub(crate) families: Vec<usize>,
    /// Functions of the module for types with these traits.
    pub(crate) open_funcs: Vec<usize>,
    /// Types that only the code that is written knows by their names, and that have such a trait.
    pub(crate) open_types: Vec<Type>,
    /// The implementation that isn't finished. Its functions can't be called yet.
    pub(crate) unfinished: Option<usize>,
}

/// Writes a program without an interface that does more than run it.
pub fn pure(seed: u64, settings: Settings) -> Case {
    let mut seed = seed;
    loop {
        let mut g = Gen::new(seed, settings);
        let case = g.pure_program();
        if nested::has_nested(&case.program) == settings.nested {
            return case;
        }
        seed = g.rng.bits();
    }
}

/// Writes a program with an interface and a script for it.
pub fn interface(seed: u64, settings: Settings) -> Case {
    let mut seed = seed ^ 0x005e_ed0f_1e55;
    // Few programs run for so long that even this crate gives up. Those are of no use.
    loop {
        let mut g = Gen::new(seed, settings);
        let case = g.interface_program();
        if let Some(mut case) = case.filter(|c| nested::has_nested(&c.program) == settings.nested) {
            if settings.watched {
                case.watch = if g.chance(30) {
                    Watch::Moving
                } else {
                    Watch::Views
                };
                if case.watch == Watch::Moving {
                    case.expected = None;
                }
            }
            return case;
        }
        seed = g.rng.bits();
    }
}

impl Gen {
    /// A generator that has written nothing.
    pub fn new(seed: u64, set: Settings) -> Self {
        let mut rng = Rng::new(seed);
        let has = set.allowed.some(&mut rng, set.mixing);
        let g = Self {
            rng,
            p: Program::empty(),
            set,
            has,
            scopes: vec![Vec::new()],
            matched: Vec::new(),
            consts: Vec::new(),
            callable: Vec::new(),
            lending: Vec::new(),
            trace: None,
            effects: false,
            result: None,
            loops: 0,
            lambdas: 0,
            around: None,
            contexts: Vec::new(),
            services: Vec::new(),
            implementations: Vec::new(),
            components: Vec::new(),
            cell_types: Vec::new(),
            used_names: std::collections::HashSet::new(),
            same: None,
            families: Vec::new(),
            open_funcs: Vec::new(),
            open_types: Vec::new(),
            unfinished: None,
            provided: Vec::new(),
        };
        g.learn();
        g
    }

    /// To be called after every new declaration of a type or function.
    pub(crate) fn learn(&self) {
        own::Types(&self.p).learn();
    }

    /// A new name in small letters.
    pub(crate) fn name(&mut self) -> Id {
        const WORDS: &[&str] = &[
            "apple", "birch", "cedar", "daisy", "elm", "fern", "grape", "hazel", "iris", "jade",
            "kiwi", "lemon", "maple", "nut", "olive", "pear", "quince", "rose", "sage", "tulip",
            "umber", "vine", "willow", "yew", "zinnia", "amber", "beech", "clover", "dill",
            "eager", "frost", "ginger", "honey", "ivory", "juniper", "koala", "lily", "mint",
            "nettle", "onion", "pine", "quartz", "reed", "straw", "thyme", "violet", "wheat",
            "yarrow", "é_x", "ß", "名前",
        ];
        let words = if self.has.unicode {
            WORDS
        } else {
            &WORDS[..WORDS.len() - 3]
        };
        let word = *self.rng.pick(words);
        self.unused_name(word)
    }

    /// A new name for a type or component.
    pub(crate) fn upper_name(&mut self) -> Id {
        const WORDS: &[&str] = &[
            "Anchor", "Beacon", "Cabin", "Dune", "Ember", "Forge", "Gable", "Harbor", "Island",
            "Jetty", "Kiln", "Ledge", "Meadow", "Nook", "Orchard", "Parcel", "Quarry", "Ridge",
            "Shelter", "Tower", "Urn", "Vault", "Wharf", "Yard",
        ];
        let word = *self.rng.pick(WORDS);
        self.unused_name(word)
    }

    fn unused_name(&mut self, word: &str) -> Id {
        let mut name = word.to_string();
        let mut n = 2;
        while !self.used_names.insert(name.clone()) {
            name = format!("{word}{n}");
            n += 1;
        }
        self.p.add_name(&name)
    }

    /// Something that can or can't be known, as often as the settings say.
    pub(crate) fn chance(&mut self, percent: u32) -> bool {
        self.rng.chance(percent)
    }

    pub(crate) fn bind(&mut self, id: Id, ty: Type, is_var: bool) {
        let local = Local {
            id,
            ty,
            is_var,
            is_member: false,
        };
        self.scopes
            .last_mut()
            .expect("there is a block")
            .push(local);
    }

    /// Runs `f` with a block of its own for names.
    pub(crate) fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        self.scopes.push(Vec::new());
        let value = f(self);
        self.scopes.pop();
        value
    }

    /// All names in scope, the innermost last.
    pub(crate) fn locals(&self) -> impl Iterator<Item = &Local> {
        self.scopes.iter().flatten()
    }

    /// Whether a function of the library can't be called by its name alone, because `self` has a
    /// member that is called like it.
    pub(crate) fn is_hidden(&self, name: &str) -> bool {
        let this = self
            .locals()
            .find(|l| l.id == crate::program::SELF)
            .map(|l| self.base_of(&l.ty));
        match this {
            Some(Type::Int(_) | Type::Float | Type::Float32 | Type::Dim(_)) => name == "clamp",
            Some(Type::List(_)) => matches!(name, "min" | "max"),
            _ => false,
        }
    }

    /// Names of a type. In lambdas, variables aren't used: they would be copies, with a warning if
    /// they change later.
    pub(crate) fn locals_of(&self, ty: &Type) -> Vec<Local> {
        self.locals()
            .filter(|l| l.ty == *ty && (self.lambdas == 0 || !l.is_var || l.is_member))
            .cloned()
            .collect()
    }

    pub(crate) fn read(&self, local: &Local) -> Expr {
        let kind = if local.is_member {
            Kind::Member(local.id)
        } else {
            Kind::Var(local.id)
        };
        Expr::new(kind, local.ty.clone())
    }
}
