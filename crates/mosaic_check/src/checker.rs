//! What is known about the program while it is checked, and the order in which everything happens.

use std::sync::Arc;

use mosaic_base::{Diagnostic, FileId, IndexVec, Span, Symbol};
use mosaic_ir::{
    Code, CompId, ContextId, EnumId, Expr, ExprKind, ExternId, Func, FuncBody, FuncId, Global,
    GlobalId, OpaqueId, Program, RefinedId, ServiceId, StructId, TraitId, Ty, TyId, TypeTable,
    print,
};
use mosaic_locale::files::{File, Texts};
use mosaic_syntax::ast;

use crate::apps::Apps;
use crate::assets::{Asset, Seen};
use crate::collect::ModuleTree;
use crate::comps::specs::Takes;
use crate::comps::{CompInfo, ViewSig};
use crate::decl::{
    AliasDecl, AliasId, DefaultOf, Entry, Extend, ExtendId, FuncInfo, Head, Member, MemberId,
    Module, ModuleId, OpaqueDecl, OpaqueDeclId, Other, OtherId, Owner, ParamSig, Place, PublicId,
    PublicModule, Sig, Structural, TypeParams,
};
use crate::effects::Effect;
use crate::externs::ExternInfo;
use crate::finish::Broken;
use crate::hash::{Map, Set};
use crate::index::{DefinitionId, SemanticIndex};
use crate::kernels::Kernels;
use crate::lang::Lang;
use crate::look::{Here, Look, Looked, look};
use crate::project::Project;
use crate::shared::Known;
use crate::templates::Templates;
use crate::themes::Themes;
use crate::tokens::Tokens;

/// Nobody writes a type with more parts. But a few names for tuples of tuples lead to more of them than any computer can hold.
const LARGEST_TYPE: u32 = 2000;

/// What checking a [`Project`] gives.
#[derive(Debug, Default)]
pub struct Checked {
    /// The program, still with type parameters. Without errors among the diagnostics it is valid, and ready for
    /// [`mosaic_ir::mono`].
    pub program: Program,
    /// Everything that is wrong, in the order of files and positions, with what the parser found.
    pub diagnostics: Vec<Diagnostic>,
    /// Definitions, references and types, for editors.
    pub index: SemanticIndex,
    /// The files that `asset` names, each once.
    pub assets: Vec<Asset>,
    /// The texts that people read. Empty for a program that has neither translations nor a `language`, and for one with mistakes.
    pub texts: Texts,
    /// The translations of the package that was checked, without those of its dependencies.
    pub translations: Vec<File>,
    /// The other files and folders that matter to the program, as they were. Checking it again after one of them
    /// [has changed](Seen::has_changed) can give something else.
    pub seen: Vec<Seen>,
}

impl Checked {
    /// True when nothing is wrong enough to reject the program.
    pub fn is_ok(&self) -> bool {
        !self.diagnostics.iter().any(Diagnostic::is_error)
    }
}

/// A constant.
#[derive(Clone)]
pub(crate) struct GlobalInfo<'a> {
    pub ast: &'a ast::Const,
    pub module: ModuleId,
    /// The type it is a member of.
    pub owner: Option<ExtendId>,
    pub state: GlobalState,
    pub effects: Vec<Effect>,
    /// Constants and functions that its value mentions, to find circles.
    pub uses: Vec<(Mention, Span)>,
    pub def: DefinitionId,
}

/// Something that code mentions, whether it would run or not.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Mention {
    Const(GlobalId),
    Func(FuncId),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GlobalState {
    New,
    /// Its value is being checked, which is where its type comes from.
    Open,
    Done,
}

/// A service as others see it.
#[derive(Clone)]
pub(crate) struct ServiceInfo<'a> {
    pub place: Place<&'a ast::Service>,
    /// Functions and cells by name.
    pub members: Map<Symbol, ServiceMember>,
    /// How its own implementation is made, if it has code for everything. Its properties may lack values.
    pub made: Option<Arc<ViewSig>>,
    /// Where its own code is checked: what `made` makes, or `shape`. What takes it over doesn't report its mistakes again.
    pub home: Option<CompId>,
    /// Stands for the missing implementation if the service leaves something open. It isn't in the program.
    pub shape: Option<CompId>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ServiceMember {
    Method(u32),
    Cell(u32),
}

/// Everything about the program that is being checked.
#[derive(Clone)]
pub(crate) struct Checker<'a> {
    pub project: &'a Project,
    /// What was there before the files that are declared now, or were declared last.
    pub known: Known,
    /// What an editor asks.
    pub look: Look<'a>,
    /// The declarations that [`Look::code`] is about.
    pub only: Option<Span>,
    /// The answer.
    pub here: Here,
    pub program: Program,
    pub diagnostics: Vec<Diagnostic>,
    pub index: SemanticIndex,

    pub modules: IndexVec<ModuleId, Module<'a>>,
    pub tree: ModuleTree,
    /// What the files of the library know: all of it, except for the parts that nothing else in it uses.
    pub library: Map<Symbol, Entry>,
    /// What every module knows without an import.
    pub prelude: Map<Symbol, Entry>,
    /// Services and contexts of the library that are found where one is meant.
    pub behind_words: Map<Symbol, Entry>,
    pub publics: IndexVec<PublicId, PublicModule>,
    pub structs: IndexVec<StructId, Place<&'a ast::Struct>>,
    /// Those that are made for the events of a component have no declaration.
    pub enums: IndexVec<EnumId, Place<Option<&'a ast::Enum>>>,
    pub traits: IndexVec<TraitId, Option<Place<&'a ast::Trait>>>,
    pub contexts: IndexVec<ContextId, Place<&'a ast::Context>>,
    pub services: IndexVec<ServiceId, ServiceInfo<'a>>,
    pub others: IndexVec<OtherId, Other<'a>>,
    /// What everything that views can call looks like from outside.
    pub views: Map<OtherId, Arc<ViewSig>>,
    /// Everything with instances, as in [`Program::comps`].
    pub comps: IndexVec<CompId, CompInfo<'a>>,
    pub tokens: Tokens<'a>,
    pub themes: Themes<'a>,
    pub templates: Templates<'a>,
    /// The `extern` blocks, as in the program.
    pub externs: IndexVec<ExternId, ExternInfo<'a>>,
    /// Copies of components for templates that depend on their size.
    pub sized: crate::body::AllSized,
    /// What tells components whether their optional events are handled.
    pub heard: crate::heard::Heard,
    pub kernels: Kernels<'a>,
    /// Functions with parameters for components and views, with what each of their first locals takes.
    pub takes_views: Map<FuncId, Vec<Takes>>,
    /// The type that is being resolved can be `Component` or `ViewFacts`.
    pub allows_views: bool,
    /// The type of a property of a component, which alone can be a `TextPart`.
    pub allows_part: Option<Span>,
    pub aliases: IndexVec<AliasId, AliasDecl<'a>>,
    pub opaque_decls: IndexVec<OpaqueDeclId, OpaqueDecl<'a>>,
    /// The declaration and type arguments of each opaque type.
    pub opaques: IndexVec<OpaqueId, (OpaqueDeclId, Vec<TyId>)>,
    pub opaque_ids: Map<(OpaqueDeclId, Vec<TyId>), OpaqueId>,
    /// `T[4]`, by the type of the items and how many there are.
    pub fixed_lists: Map<(TyId, i128), TyId>,
    /// Conditions of refinement types, with the module that they are in.
    pub refined: IndexVec<mosaic_ir::RefinedId, Place<&'a ast::Alias>>,
    pub funcs: IndexVec<FuncId, FuncInfo<'a>>,
    pub globals: IndexVec<GlobalId, GlobalInfo<'a>>,

    pub extends: IndexVec<ExtendId, Extend<'a>>,
    pub members: IndexVec<MemberId, Member>,
    /// Members by the head of the type and their name.
    pub by_name: Map<(Head, Symbol), Vec<MemberId>>,
    /// All members of a type, for suggestions and clashes.
    pub by_head: Map<Head, Vec<MemberId>>,
    /// Implementations of each trait, as places in [`Program::impls`].
    pub impls: Map<TraitId, Vec<u32>>,
    /// Bounds that type arguments must have, looked at when all implementations are known.
    pub obligations: Vec<crate::types::Obligation>,
    /// The block of each entry in [`Program::impls`].
    pub impl_blocks: Vec<ExtendId>,
    /// Traits that have a function with a name, with its place among their functions.
    pub trait_methods: Map<Symbol, Vec<(TraitId, u32)>>,
    /// Functions with a sign as their name that are reported.
    pub wrong_signs: Set<FuncId>,
    pub trait_types: crate::trait_types::TypesOfTraits<'a>,

    pub struct_names: IndexVec<StructId, TypeParams>,
    pub enum_names: IndexVec<EnumId, TypeParams>,
    pub trait_names: IndexVec<TraitId, TypeParams>,
    /// The services that a service implements with `for` or a component provides, with the places of their names there.
    pub implemented: Vec<(Span, ServiceId)>,
    /// Definitions of the states and computed values of services.
    pub service_cells: Map<(ServiceId, Symbol), DefinitionId>,
    /// Values of services without a written type that need their own types, and where one is used that isn't known yet.
    pub service_value_cycles: Vec<(Symbol, Span)>,
    /// Definitions of all members of services, by their names in the text.
    pub service_defs: Map<Span, DefinitionId>,
    /// The enums of the events of components.
    pub event_enums: Map<OtherId, EnumId>,
    /// Contexts that stand for settings of the window of a test: `dark`, `theme` and others.
    pub settings: Map<Symbol, ContextId>,
    /// The test that is being checked has given itself a `TestClock`.
    pub test_has_clock: bool,
    pub apps: Apps<'a>,
    pub assets: Vec<Asset>,
    pub seen: Vec<Seen>,
    /// Opens files whose path is computed.
    pub opener: crate::paths::Opener<'a>,
    pub struct_sigs: Map<StructId, Arc<Sig>>,
    pub case_sigs: Map<(EnumId, u32), Arc<Sig>>,
    pub structural: Map<(TyId, Structural), bool>,
    /// Structs with private fields whose modules say that they are `Codable`, and the blocks that say it.
    pub codable: Set<StructId>,
    pub codable_blocks: Set<ExtendId>,
    pub lang: Lang,
    /// What is kept to find texts for people.
    pub notes: crate::language::Notes<'a>,
    /// The texts that people read, found at the end.
    pub texts: Texts,
    /// The translations of the package that is checked.
    pub translations: Vec<File>,
    /// The tags in all texts that `markdown.files` reads.
    pub tags: Vec<crate::tags::Tag>,
    /// The type of a parameter that may be what is behind an effect. There, `Layer` means that.
    pub behind_at: Option<Span>,

    /// Default values that were checked.
    pub defaults: Map<DefaultOf, crate::body::DefaultValue>,
    /// Effects of defaults of parameters and fields.
    pub default_effects: Vec<Vec<Effect>>,
    /// Effects of the numbers after `sampled` in kernels.
    pub sample_effects: Vec<Vec<Effect>>,
    /// Effects of the defaults of contexts.
    pub context_effects: Vec<Vec<Effect>>,
    /// Statements that may do nothing, which is known when effects are.
    pub pending_unused: Vec<crate::effects::PendingUnused>,
    /// Warnings about variables that change after lambdas have copied them.
    pub pending_stale: Vec<crate::kept::PendingStale>,
    /// Warnings about calls whose arguments lie crosswise, with the same arguments the straight way.
    pub pending_crosswise: Vec<(crate::body::Order<'a>, Diagnostic)>,
    /// Calls whose arguments carry the names of their parameters.
    pub straight: Vec<crate::body::Order<'a>>,
    /// How many pieces of code were checked, each on its own.
    pub bodies: u32,
    /// Functions used as values of types that promise to have no effects.
    pub passed: Vec<crate::effects::Passed>,
    /// The functions among the values that views give to properties.
    pub asked: Vec<crate::effects::Asked>,
    /// For each quantifier, what its condition and body do.
    pub quantified: Vec<Vec<Effect>>,
    /// For each handler for `drop` with a condition, what that does.
    pub drop_conditions: Vec<Vec<Effect>>,
    /// Calls of `in_background`.
    pub works: Vec<crate::background::Work>,
    /// The functions after `await` and `spawn` in works. The word before them is reported.
    pub waited_in_works: Vec<Span>,
    /// What each function does, found after all code was checked.
    pub does: Vec<crate::effects::Does>,
    /// Values whose fit is decided by evaluating them, when all functions are there.
    pub pending_proofs: Vec<crate::consts::PendingProof>,
    /// Tests and `render`s with an entry after `with` that stands for nothing, so that what they lack isn't known.
    pub unclear_with: Set<Span>,
    /// Patterns of arms behind an arm for `none`, where `_` matches nothing that a name doesn't.
    pub behind_none: Set<Span>,
    /// Unknown names that an import makes known, and where each was reported, so that one missing import is one error.
    pub reported: Map<(ModuleId, Symbol), Span>,
    /// Type parameters that nothing declares, each with the item that should, and where it was reported.
    pub undeclared: Map<(Span, Symbol), Span>,
    /// Facts at each place are only followed when there is a refinement type to prove something for.
    pub follow_facts: bool,
    /// Values as proofs see them.
    pub terms: crate::refine::Terms,
    /// What proofs know about refinement types whose conditions have no mistakes.
    pub refinements: Map<RefinedId, Option<crate::refine::Refinement>>,
    /// Names of functions that change what they are called on.
    pub mutating: Set<Symbol>,
    /// Names of functions that need a service or context.
    pub needing: Set<Symbol>,
    /// Names of functions in another language that may give something else each time.
    pub asking: Set<Symbol>,
    /// Functions of components that are known to only read states.
    pub only_read: Set<FuncId>,
    /// States that a call lends to a function, with the component they belong to.
    pub lent_states: Vec<(FuncId, mosaic_ir::CellId, Option<mosaic_ir::CompId>, Span)>,
    /// Modules with something that isn't checked yet, such as components, where nobody can tell what is unused.
    pub partial: Set<ModuleId>,
    /// Mistakes in how files are written.
    pub broken: Broken,
    /// What the program uses of the library, where that decides what is checked.
    pub used: crate::used::Used<'a>,
    /// Members of extensions of types that don't exist. They are missing where they were meant to be.
    pub homeless: Set<Symbol>,
    /// How many parts each type has.
    type_sizes: Vec<u32>,
    /// Somebody asked for a type that is too large, which isn't reported yet.
    has_too_large: bool,
    /// Types with an extension for a trait that doesn't exist. Nobody knows which one they were meant to have.
    pub without_trait: Vec<(TyId, usize)>,
    /// Names of type parameters with a bound that doesn't exist, in the modules where they are.
    pub unbound: Set<(ModuleId, Symbol)>,
    /// Names of a `let` or `var` with a written type, the types and the values.
    pub typed_lets: Vec<(Span, Span, &'a ast::Expr)>,
    /// Something with type parameters that shows views is given a type with a `View` for one of them.
    pub gives_views: bool,
    flags: Vec<Flags>,
}

/// What a type mentions, so that most substitutions can stop early.
#[derive(Clone, Copy, Default)]
struct Flags {
    params: bool,
    error: bool,
    /// Has unknowns of a call whose type arguments are being found.
    open: bool,
}

/// Checks a project: every module, with the standard library.
///
/// This always starts from the beginning, except that files which haven't changed aren't parsed again.
pub fn check(project: &Project) -> Checked {
    let looked = look(project, &Look::default());
    looked.expect("nothing stops it").checked
}

impl<'a> Checker<'a> {
    /// One that knows nothing, not even the library.
    pub fn empty(project: &'a Project, look: Look<'a>) -> Self {
        Self {
            project,
            known: Known::default(),
            look,
            only: None,
            here: Here::default(),
            program: Program::default(),
            diagnostics: Vec::new(),
            index: SemanticIndex::default(),
            modules: IndexVec::new(),
            tree: ModuleTree::default(),
            library: Map::default(),
            prelude: Map::default(),
            behind_words: Map::default(),
            publics: IndexVec::new(),
            structs: IndexVec::new(),
            enums: IndexVec::new(),
            traits: IndexVec::new(),
            contexts: IndexVec::new(),
            services: IndexVec::new(),
            others: IndexVec::new(),
            views: Map::default(),
            comps: IndexVec::new(),
            tokens: Tokens::default(),
            themes: Themes::default(),
            templates: Templates::default(),
            externs: IndexVec::new(),
            sized: Default::default(),
            heard: Default::default(),
            kernels: Kernels::default(),
            takes_views: Map::default(),
            allows_views: false,
            allows_part: None,
            aliases: IndexVec::new(),
            opaque_decls: IndexVec::new(),
            opaques: IndexVec::new(),
            opaque_ids: Map::default(),
            fixed_lists: Map::default(),
            refined: IndexVec::new(),
            funcs: IndexVec::new(),
            globals: IndexVec::new(),
            extends: IndexVec::new(),
            members: IndexVec::new(),
            by_name: Map::default(),
            by_head: Map::default(),
            impls: Map::default(),
            obligations: Vec::new(),
            impl_blocks: Vec::new(),
            trait_methods: Map::default(),
            wrong_signs: Set::default(),
            trait_types: Default::default(),
            struct_names: IndexVec::new(),
            enum_names: IndexVec::new(),
            trait_names: IndexVec::new(),
            implemented: Vec::new(),
            service_cells: Map::default(),
            service_value_cycles: Vec::new(),
            service_defs: Map::default(),
            event_enums: Map::default(),
            settings: Map::default(),
            test_has_clock: false,
            apps: Apps::default(),
            assets: Vec::new(),
            seen: Vec::new(),
            opener: crate::paths::Opener::new(project),
            struct_sigs: Map::default(),
            case_sigs: Map::default(),
            structural: Map::default(),
            codable: Set::default(),
            codable_blocks: Set::default(),
            lang: Lang::default(),
            notes: Default::default(),
            texts: Texts::default(),
            translations: Vec::new(),
            tags: Vec::new(),
            behind_at: None,
            defaults: Map::default(),
            default_effects: Vec::new(),
            sample_effects: Vec::new(),
            context_effects: Vec::new(),
            pending_unused: Vec::new(),
            pending_stale: Vec::new(),
            pending_crosswise: Vec::new(),
            straight: Vec::new(),
            bodies: 0,
            passed: Vec::new(),
            asked: Vec::new(),
            quantified: Vec::new(),
            drop_conditions: Vec::new(),
            works: Vec::new(),
            waited_in_works: Vec::new(),
            does: Vec::new(),
            pending_proofs: Vec::new(),
            unclear_with: Set::default(),
            behind_none: Set::default(),
            reported: Map::default(),
            undeclared: Map::default(),
            follow_facts: false,
            terms: crate::refine::Terms::new(),
            refinements: Map::default(),
            mutating: Set::default(),
            needing: Set::default(),
            asking: Set::default(),
            only_read: Set::default(),
            partial: Set::default(),
            broken: Broken::default(),
            used: crate::used::Used::default(),
            homeless: Set::default(),
            type_sizes: Vec::new(),
            has_too_large: false,
            without_trait: Vec::new(),
            unbound: Set::default(),
            typed_lets: Vec::new(),
            gives_views: false,
            flags: Vec::new(),
            lent_states: Vec::new(),
        }
    }

    /// Does everything. `None` if it was stopped.
    pub fn run(mut self) -> Option<Looked> {
        // Names, then types, then code: each step only needs what the ones before it have found. Those of the library are there.
        let project = self.project;
        let mut files: Vec<FileId> = project.files().filter(|f| !project.is_std(*f)).collect();
        self.take_syntax(&files);
        self.find_only();
        if let Some(looked_at) = self.look.files {
            let needed = crate::needed::needed(project, looked_at, self.look.is_first);
            files.retain(|file| needed.contains(file));
        }
        self.declare(&files);
        self.prepare_facts();
        self.declare_theme_uses();
        self.bodies();
        self.theme_values();
        self.used_code();
        self.component_bodies();
        if self.is_for_show() {
            // Then it is known whether somebody shows the routes of the app.
            self.used_code();
        }
        self.apps_and_tests();
        self.used_code();
        if self.is_stopped() {
            return None;
        }
        // The rest is about the whole program.
        if self.look.files.is_none() {
            self.join_lent();
            self.finish_themes();
            self.finish_specs();
            self.kernels_in_themselves();
            self.effects();
            self.background();
            self.endless_copies();
            self.type_circles();
            self.settle_site();
            self.constants();
            self.tell_handled();
            self.finish_sized();
            self.finish_apps();
            self.finish_routes();
            self.own_files();
            self.what_targets_have();
            if !self.is_for_show() {
                self.unused_imports();
            }
            self.drop_shapes();
            self.drop_template_shapes();
            mosaic_ir::offsets::drop_idle(&mut self.program);
            mosaic_ir::effects::compute(&mut self.program);
            self.lent_to_effects();
            if !self.is_for_show() {
                // These only warn.
                self.stale_lambdas();
                self.crosswise_calls();
                self.lost_changes();
                self.lost_parts();
                self.idle_watches();
                self.unmet_conditions();
                self.unheard_events();
            }
            self.check_themes();
            self.component_rules();
            self.primitives();
            self.shaders();
            self.kernels_on_cards();
            self.languages();
            self.compute_calls();
            self.unknown_tags();
        }
        self.check_literals();
        self.index.finish();
        self.leave_out_uses_of_misfits();
        self.consume_for_all();
        if self.look.files.is_none() && !self.is_for_show() {
            self.unused_declarations();
        }
        self.needs_no_base();
        self.imports_for_fixes();
        self.finish_diagnostics();
        if self.used.lacks_icons {
            return None;
        }
        self.assets.extend(self.project.fonts());
        let checked = Checked {
            program: self.program,
            diagnostics: self.diagnostics,
            index: self.index,
            assets: self.assets,
            texts: self.texts,
            translations: self.translations,
            seen: self.seen,
        };
        let here = self.here;
        Some(Looked { checked, here })
    }

    /// Facts at each place cost time, and only proofs for refinement types ask for them.
    pub fn prepare_facts(&mut self) {
        // Lists of a fixed length can come later, in the code.
        let mut modules = self.modules.iter();
        self.follow_facts = !self.refined.is_empty() || modules.any(|module| module.ast.has_fixed);
        if !self.follow_facts {
            return;
        }
        let name = |f: &Func| {
            let name = f.name.as_str();
            Symbol::new(name.rsplit('.').next().unwrap_or(name))
        };
        let funcs = self.program.funcs.iter();
        self.mutating = funcs.filter(|f| f.inout_self).map(name).collect();
        let funcs = self.funcs.iter().zip(self.program.funcs.iter());
        let needing = funcs.filter(|(info, _)| info.needs.is_some());
        self.needing = needing.map(|(_, f)| name(f)).collect();
        let funcs = self.program.funcs.iter_enumerated();
        let asking = funcs.filter(|(id, _)| self.asks_foreign(*id));
        self.asking = asking.map(|(_, f)| name(f)).collect();
    }

    // Reporting

    pub fn report(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// Whether a module belongs to the package that is checked, so that its author reads what could be better in it. That is the
    /// library if there is nothing else.
    pub fn is_own(&self, module: ModuleId) -> bool {
        let package = self.modules[module].package;
        self.project.root().is_none_or(|root| root == package)
    }

    /// The text of a place in the program.
    pub fn text(&self, span: Span) -> &'a str {
        let file = self.project.sources.file(span.file);
        file.text
            .get(span.start as usize..span.end as usize)
            .unwrap_or("")
    }

    /// The `}` or `)` at the end of something. It is an empty place where nobody has written it yet.
    pub fn closing(&self, whole: Span, close: char) -> Span {
        let is_there = self.text(whole).ends_with(close);
        Span::new(whole.file, whole.end - u32::from(is_there), whole.end)
    }

    /// A type as it is written.
    pub fn show(&self, ty: TyId) -> String {
        // 4: something is kept for the whole process by an id, which can mean something else in the next check.
        static SHOWN: std::sync::Mutex<std::collections::BTreeMap<TyId, String>> =
            std::sync::Mutex::new(std::collections::BTreeMap::new());
        if crate::shared::mistake(4) && self.look.is_kept {
            let mut shown = SHOWN.lock().unwrap();
            let shown = shown
                .entry(ty)
                .or_insert_with(|| print::ty(&self.program, ty));
            return shown.clone();
        }
        print::ty(&self.program, ty)
    }

    // Types

    /// The id of a type. One that is too large is an error instead, which whoever asked for it has to report with
    /// [`Checker::report_too_large`].
    pub fn ty(&mut self, ty: Ty) -> TyId {
        let id = self.program.types.intern(ty);
        while self.type_sizes.len() < self.program.types.len() {
            let new = TyId(self.type_sizes.len() as u32);
            let mut size = 1_u32;
            each_part(self.kind(new), &mut |part| {
                size = size.saturating_add(self.type_sizes[part.0 as usize]);
            });
            self.type_sizes.push(size);
        }
        if self.type_sizes[id.0 as usize] > LARGEST_TYPE {
            self.has_too_large = true;
            return TypeTable::ERROR;
        }
        id
    }

    /// Reports a type that was too large, at the place that asked for it.
    pub fn report_too_large(&mut self, span: Span) {
        if std::mem::take(&mut self.has_too_large) {
            self.report(
                Diagnostic::error(
                    "type.too_large",
                    span,
                    format!("the type of this has more than {LARGEST_TYPE} parts"),
                )
                .note("a tuple of two tuples has the parts of both, so a few steps make very large ones; give what belongs together a name with a `struct`, which counts as one part"),
            );
        }
    }

    pub fn optional(&mut self, ty: TyId) -> TyId {
        self.ty(Ty::Optional(ty))
    }
    pub fn list(&mut self, ty: TyId) -> TyId {
        self.ty(Ty::List(ty))
    }
    pub fn kind(&self, ty: TyId) -> &Ty {
        self.program.types.get(ty)
    }

    fn flags(&mut self, ty: TyId) -> Flags {
        // Types are only made of types with smaller ids.
        for i in self.flags.len()..self.program.types.len() {
            let id = TyId(i as u32);
            let mut flags = Flags::default();
            match self.program.types.get(id) {
                Ty::Param(..) | Ty::SelfTy => flags.params = true,
                Ty::Error => flags.error = true,
                Ty::Infer(_) => flags.open = true,
                other => each_part(other, &mut |part| {
                    let part = self.flags[part.0 as usize];
                    flags.params |= part.params;
                    flags.error |= part.error;
                    flags.open |= part.open;
                }),
            }
            if let Ty::Opaque(opaque) = self.program.types.get(id) {
                for part in &self.opaques[*opaque].1 {
                    flags.params |= self.flags[part.0 as usize].params;
                    flags.error |= self.flags[part.0 as usize].error;
                    flags.open |= self.flags[part.0 as usize].open;
                }
            }
            self.flags.push(flags);
        }
        self.flags[ty.0 as usize]
    }

    /// Whether type parameters or `Self` occur in a type.
    pub fn has_params(&mut self, ty: TyId) -> bool {
        self.flags(ty).params
    }

    /// Whether something that was reported occurs in a type.
    pub fn has_error(&mut self, ty: TyId) -> bool {
        self.flags(ty).error
    }

    /// Whether unknowns of a call occur in a type.
    pub fn is_open(&mut self, ty: TyId) -> bool {
        self.flags(ty).open
    }

    /// Puts types in the place of type parameters and `Self`.
    pub fn subst(&mut self, ty: TyId, args: &[TyId], this: Option<TyId>) -> TyId {
        if !self.has_params(ty) {
            return ty;
        }
        self.replace(ty, &mut |c, ty| {
            if !c.has_params(ty) {
                return Some(ty);
            }
            match c.kind(ty) {
                Ty::Param(i, _) => Some(args.get(*i as usize).copied().unwrap_or(ty)),
                Ty::SelfTy => Some(this.unwrap_or(ty)),
                _ => None,
            }
        })
    }

    /// Puts what was found in the place of unknowns.
    pub fn fill(&mut self, ty: TyId, found: &[Option<TyId>]) -> TyId {
        if !self.is_open(ty) {
            return ty;
        }
        self.replace(ty, &mut |c, ty| {
            if !c.is_open(ty) {
                return Some(ty);
            }
            match c.kind(ty) {
                Ty::Infer(i) => Some(found.get(*i as usize).copied().flatten().unwrap_or(ty)),
                _ => None,
            }
        })
    }

    /// Which unknowns of a call occur in a type.
    pub fn unknowns(&mut self, ty: TyId) -> Vec<usize> {
        let mut seen = Vec::new();
        self.replace(ty, &mut |c, ty| {
            if let Ty::Infer(i) = c.kind(ty) {
                seen.push(*i as usize);
            }
            let is_done = !c.is_open(ty) || matches!(c.kind(ty), Ty::Infer(_));
            is_done.then_some(ty)
        });
        seen
    }

    /// Makes a type anew from its parts, where `f` doesn't say what a part becomes.
    fn replace(&mut self, ty: TyId, f: &mut dyn FnMut(&mut Self, TyId) -> Option<TyId>) -> TyId {
        if let Some(new) = f(self, ty) {
            return new;
        }
        let kind = self.program.types.get(ty).clone();
        let mut all = |c: &mut Self, parts: Vec<TyId>| -> Vec<TyId> {
            parts.into_iter().map(|p| c.replace(p, f)).collect()
        };
        let new = match kind {
            Ty::Optional(t) => Ty::Optional(all(self, vec![t])[0]),
            Ty::List(t) => Ty::List(all(self, vec![t])[0]),
            Ty::Set(t) => Ty::Set(all(self, vec![t])[0]),
            Ty::Task(t) => Ty::Task(all(self, vec![t])[0]),
            Ty::Map(k, v) => {
                let new = all(self, vec![k, v]);
                Ty::Map(new[0], new[1])
            }
            Ty::Tuple(parts) => Ty::Tuple(all(self, parts)),
            Ty::Struct(id, parts) => Ty::Struct(id, all(self, parts)),
            Ty::Enum(id, parts) => Ty::Enum(id, all(self, parts)),
            Ty::Func {
                is_async,
                params,
                ret,
            } => Ty::Func {
                is_async,
                params: all(self, params),
                ret: all(self, vec![ret])[0],
            },
            Ty::Opaque(id) => {
                let (decl, parts) = self.opaques[id].clone();
                let parts = all(self, parts);
                return self.opaque(decl, parts);
            }
            other => other,
        };
        self.ty(new)
    }

    pub fn subst_all(&mut self, tys: &[TyId], args: &[TyId], this: Option<TyId>) -> Vec<TyId> {
        tys.iter().map(|t| self.subst(*t, args, this)).collect()
    }

    /// The type of an opaque declaration with these type arguments.
    pub fn opaque(&mut self, decl: OpaqueDeclId, args: Vec<TyId>) -> TyId {
        if let Some(id) = self.opaque_ids.get(&(decl, args.clone())) {
            let id = *id;
            return self.ty(Ty::Opaque(id));
        }
        let mut name = self.opaque_decls[decl].name;
        if !args.is_empty() {
            let args: Vec<String> = args.iter().map(|a| self.show(*a)).collect();
            name = Symbol::new(&format!("{name}<{}>", args.join(", ")));
        }
        let id = self.program.opaques.push(mosaic_ir::Opaque {
            name,
            foreign: self.opaque_decls[decl].foreign.clone(),
            close: None,
            cancel: None,
        });
        self.opaques.push((decl, args.clone()));
        self.opaque_ids.insert((decl, args), id);
        self.ty(Ty::Opaque(id))
    }

    /// The type below any refinements.
    pub fn underlying(&self, mut ty: TyId) -> TyId {
        while let Ty::Refined(id) = self.program.types.get(ty) {
            ty = self.program.refined[*id].base;
        }
        ty
    }

    /// The conditions of a refinement type: its own, and those of the types that it is based on.
    pub fn conditions(&self, id: RefinedId) -> Vec<FuncId> {
        let mut all = Vec::new();
        let mut at = Some(id);
        while let Some(id) = at {
            let refined = &self.program.refined[id];
            all.push(refined.condition);
            at = match self.program.types.get(refined.base) {
                Ty::Refined(base) => Some(*base),
                _ => None,
            };
        }
        all
    }

    /// The type below every `?` at the end.
    pub fn below_optionals(&self, mut ty: TyId) -> TyId {
        while let Ty::Optional(inner) = self.program.types.get(ty) {
            ty = *inner;
        }
        ty
    }

    /// Makes `pattern`, whose type parameters are unknown, equal to `actual`. What is found is put into `found`.
    pub fn unify(&self, pattern: TyId, actual: TyId, found: &mut [Option<TyId>]) -> bool {
        self.unify_with::<false>(pattern, actual, found)
    }

    /// The same for a call, where [`Ty::Infer`] stands for what is unknown, and type parameters are those of the caller.
    pub fn unify_call(&self, pattern: TyId, actual: TyId, found: &mut [Option<TyId>]) -> bool {
        self.unify_with::<true>(pattern, actual, found)
    }

    fn unify_with<const CALL: bool>(
        &self,
        pattern: TyId,
        actual: TyId,
        found: &mut [Option<TyId>],
    ) -> bool {
        let types = &self.program.types;
        if actual == TypeTable::ERROR || pattern == TypeTable::ERROR {
            // The items of a `List<X>` where there is no `X` have no type, and that is reported already.
            if let Ty::Param(i, _) = types.get(pattern)
                && !CALL
                && let Some(slot @ None) = found.get_mut(*i as usize)
            {
                *slot = Some(TypeTable::ERROR);
            }
            return true;
        }
        let one =
            |a: TyId, b: TyId, found: &mut [Option<TyId>]| self.unify_with::<CALL>(a, b, found);
        let all = |a: &[TyId], b: &[TyId], found: &mut [Option<TyId>]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| one(*a, *b, found))
        };
        let unknown = match types.get(pattern) {
            Ty::Param(i, _) if !CALL => Some(*i),
            Ty::Infer(i) if CALL => Some(*i),
            _ => None,
        };
        // An expected type can have unknowns of the call around, which say nothing.
        if CALL && matches!(types.get(actual), Ty::Infer(_)) {
            return true;
        }
        if let Some(i) = unknown {
            return match found.get_mut(i as usize) {
                Some(Some(known)) => {
                    let known = *known;
                    known == actual
                        || known == TypeTable::ERROR
                        || (CALL && self.unify_with::<CALL>(known, actual, &mut []))
                }
                Some(slot) => {
                    *slot = Some(actual);
                    true
                }
                None => pattern == actual,
            };
        }
        match (types.get(pattern), types.get(actual)) {
            (Ty::Optional(a), Ty::Optional(b))
            | (Ty::List(a), Ty::List(b))
            | (Ty::Set(a), Ty::Set(b))
            | (Ty::Task(a), Ty::Task(b)) => one(*a, *b, found),
            (Ty::Map(a, b), Ty::Map(c, d)) => one(*a, *c, found) && one(*b, *d, found),
            (Ty::Tuple(a), Ty::Tuple(b)) => all(a, b, found),
            (Ty::Struct(x, a), Ty::Struct(y, b)) => x == y && all(a, b, found),
            (Ty::Enum(x, a), Ty::Enum(y, b)) => x == y && all(a, b, found),
            (Ty::Opaque(x), Ty::Opaque(y)) => {
                let ((x, a), (y, b)) = (&self.opaques[*x], &self.opaques[*y]);
                x == y && all(a, b, found)
            }
            (
                Ty::Func {
                    is_async: x,
                    params: a,
                    ret: r,
                },
                Ty::Func {
                    is_async: y,
                    params: b,
                    ret: s,
                },
            ) => x == y && all(a, b, found) && one(*r, *s, found),
            _ => pattern == actual,
        }
    }

    /// The head that members of a type are found by.
    pub fn head(&self, ty: TyId) -> Option<Head> {
        crate::decl::head(self.kind(ty), |id| self.opaques[id].0)
    }

    // Declaring

    /// Makes room for a function whose signature comes later.
    pub fn new_func(&mut self, name: Symbol, span: Span, info: FuncInfo<'a>) -> FuncId {
        let id = self.program.funcs.push(Func {
            name,
            span,
            owner: None,
            generics: Vec::new(),
            locals: IndexVec::new(),
            captures: 0,
            params: 0,
            defaults: Vec::new(),
            inout_self: false,
            ret: TypeTable::VOID,
            is_async: false,
            body: FuncBody::None,
            needs: Vec::new(),
            reads: Default::default(),
            writes: Default::default(),
            is_pure: true,
        });
        let same = self.funcs.push(info);
        debug_assert_eq!(id, same);
        id
    }

    /// Makes room for a constant whose type and value come later.
    pub fn new_global(&mut self, name: Symbol, info: GlobalInfo<'a>) -> GlobalId {
        let span = info.ast.name.span;
        self.globals.push(info);
        self.program.globals.push(Global {
            name,
            ty: TypeTable::ERROR,
            value: Code::constant(Expr::new(ExprKind::Error, TypeTable::ERROR, span)),
            span,
        })
    }

    /// The signature of a function, as callers see it.
    pub fn sig(&self, func: FuncId) -> Arc<Sig> {
        self.funcs[func]
            .sig
            .clone()
            .expect("signatures are resolved before code")
    }

    /// A parameter as it is declared: `x: int`.
    fn show_param(&self, param: &ParamSig) -> String {
        let ty = self.show(param.ty);
        if param.name == Symbol::EMPTY {
            ty
        } else {
            format!("{}: {ty}", param.name)
        }
    }

    /// The parameters of a function as they are declared.
    pub fn show_params(&self, sig: &Sig) -> String {
        let params = sig
            .params
            .iter()
            .map(|p| format!("`{}`", self.show_param(p)));
        params.collect::<Vec<_>>().join(", ")
    }

    /// A function with its parameters: `to(x: int)`.
    pub fn show_head(&self, sig: &Sig) -> String {
        let params: Vec<String> = sig.params.iter().map(|p| self.show_param(p)).collect();
        format!("{}({})", sig.name, params.join(", "))
    }

    /// Whether an enum is `Load`, the type of an `async computed`.
    pub fn is_load(&self, id: EnumId) -> bool {
        self.lang.enums.get(&Symbol::new("Load")) == Some(&id)
    }

    /// The name of a function as code writes it. Members of a component know each other without it.
    pub fn func_name(&self, func: FuncId) -> Symbol {
        let name = self.program.funcs[func].name;
        match (self.funcs[func].owner, name.as_str().rsplit_once('.')) {
            (Owner::Component(_) | Owner::Theme(_), Some((_, own))) => Symbol::new(own),
            _ => name,
        }
    }

    /// Whether what `func` belongs to makes it one that can have effects without saying so.
    pub fn is_of_instance(&self, func: FuncId) -> bool {
        matches!(
            self.funcs[func].owner,
            Owner::Service(_) | Owner::Component(_)
        ) || self.program.funcs[func].owner.is_some()
    }
}

/// Calls `f` for the types that a type is made of.
pub(crate) fn each_part(ty: &Ty, f: &mut dyn FnMut(TyId)) {
    match ty {
        Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => f(*t),
        Ty::Map(k, v) => {
            f(*k);
            f(*v);
        }
        Ty::Tuple(parts) | Ty::Struct(_, parts) | Ty::Enum(_, parts) => {
            parts.iter().copied().for_each(f);
        }
        Ty::Func { params, ret, .. } => {
            params.iter().copied().for_each(&mut *f);
            f(*ret);
        }
        _ => {}
    }
}
