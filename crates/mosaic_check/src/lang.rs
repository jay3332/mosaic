//! What the language itself knows of its library.

use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_ir::{
    EnumId, FuncBody, FuncId, GenericParam, Local, StructId, TraitId, Ty, TyId, TypeTable, ViewKind,
};

use crate::checker::Checker;
use crate::decl::{
    Def, FuncInfo, Module, ModuleId, OpaqueDeclId, OtherId, Owner, Structural, TypeDef,
};
use crate::hash::Map;
use crate::library::{ASSET_MEMBERS, CLI, MARKDOWN};
use crate::syms::sym;

/// Declarations of the standard library that the language refers to.
#[derive(Clone, Default)]
pub(crate) struct Lang {
    pub result: Option<EnumId>,
    pub order: Option<EnumId>,
    pub comparable: Option<TraitId>,
    /// `Hashed`, with `hash()`, which everything `Hashable` has.
    pub hashed: Option<TraitId>,
    /// `std.binary.Binary`
    pub binary: Option<TraitId>,
    pub describable: Option<TraitId>,
    pub image: Option<OpaqueDeclId>,
    /// `ModelData`, which `asset("chair.glb")` gives.
    pub model: Option<StructId>,
    /// `Media`, which `asset("song.mp3")` gives.
    pub media: Option<StructId>,
    /// `Lanes<T>`, what most versions of kernels work on.
    pub lanes: Option<OpaqueDeclId>,
    pub asset: Option<FuncId>,
    /// The module of `asset.text`, `asset.names` and others, which are found through the function `asset`.
    pub asset_members: Option<ModuleId>,
    pub asset_text: Option<FuncId>,
    pub asset_names: Option<FuncId>,
    pub asset_bytes: Option<FuncId>,
    pub asset_value: Option<FuncId>,
    /// `image.url`, when something has asked for it.
    image_url: Option<FuncId>,
    /// Looks up a path that is computed.
    pub asset_opened: Option<FuncId>,
    /// Where a file that comes with the program is, as an address in a text.
    pub asset_address: Option<FuncId>,
    /// `url.full`, and what the checker writes for it.
    pub url_full: Option<FuncId>,
    pub own_site: Option<FuncId>,
    /// `feed.write`, whose addresses are those of `url.full`.
    pub feed_write: Option<FuncId>,
    /// What the arguments `command` and `commands` of views call.
    pub commands: Option<Commands>,
    /// `facts.is_open`, which wants the name of a time zone.
    pub facts_is_open: Option<FuncId>,
    /// The files that the program has at addresses of its own, and what is in them.
    pub own_files: Option<FuncId>,
    pub own_answer: Option<FuncId>,
    pub own_text: Option<FuncId>,
    pub own_bytes: Option<FuncId>,
    pub markdown_files: Option<FuncId>,
    /// What the checker makes for `markdown.files`, and the function that goes on with it.
    pub markdown_found: Option<FuncId>,
    pub markdown_made: Option<FuncId>,
    /// The module of programs for the command line, its function that reads their arguments, and the one that shows views below the prompt.
    pub cli: Option<ModuleId>,
    pub cli_parse: Option<FuncId>,
    pub cli_show: Option<FuncId>,
    /// What `cli.show` is without a type for an answer.
    pub cli_show_alone: Option<FuncId>,
    pub storage_save: Option<FuncId>,
    pub storage_load: Option<FuncId>,
    pub http_download: Option<FuncId>,
    pub http_subscribe: Option<FuncId>,
    pub http_upload: Option<FuncId>,
    /// What is behind an effect. It has the name of a component, so only the library itself finds it by its name.
    pub layer: Option<OpaqueDeclId>,
    /// `Canvas`, on which a `draw` paints.
    pub canvas: Option<OpaqueDeclId>,
    /// Paints a shader without a graphics card.
    pub paint_pixels: Option<FuncId>,
    pub panic: Option<FuncId>,
    pub print: Option<FuncId>,
    pub claim: Option<FuncId>,
    pub in_background: Option<FuncId>,
    pub encode: Option<FuncId>,
    pub decode: Option<FuncId>,
    pub min: Option<FuncId>,
    pub max: Option<FuncId>,
    pub clamp: Option<FuncId>,
    /// The declarations of the arguments that every view of a kind takes, by the number of the kind. In the library they have the names of
    /// the types, `View` and `ScenePart`. They aren't components by themselves.
    pub every: [Option<OtherId>; ViewKind::ALL.len()],
    /// `list.at`, made here.
    pub list_at: Option<FuncId>,
    /// `map.get`, made here.
    pub map_get: Option<FuncId>,
    /// Style types by name.
    pub enums: Map<Symbol, EnumId>,
    pub structs: Map<Symbol, StructId>,
}

/// Functions for the commands of a view, in `core.commands`.
#[derive(Clone, Copy)]
pub(crate) struct Commands {
    /// Does the first of some commands that has a key, and says whether there is one.
    pub hears: FuncId,
    /// Whether one of them has a key.
    pub has: FuncId,
    /// Does a command after a click.
    pub clicked: FuncId,
    /// Whether it can't be done now.
    pub is_off: FuncId,
    /// Its keys for assistive technology.
    pub spoken: FuncId,
}

impl Commands {
    fn of(module: &Module) -> Option<Self> {
        let func = |name: &str| module.func(Symbol::new(name));
        Some(Self {
            hears: func("hears")?,
            has: func("has")?,
            clicked: func("clicked")?,
            is_off: func("is_off")?,
            spoken: func("spoken")?,
        })
    }
}

impl Checker<'_> {
    /// Finds what the language itself refers to in the standard library.
    pub fn well_known(&mut self) {
        let entries: Vec<(Symbol, Def)> = self.library.iter().map(|(n, e)| (*n, e.def)).collect();
        let lang = &mut self.lang;
        for (name, def) in entries {
            match def {
                Def::Type(TypeDef::Enum(id)) => {
                    lang.enums.insert(name, id);
                }
                Def::Type(TypeDef::Struct(id)) => {
                    lang.structs.insert(name, id);
                }
                Def::Trait(id) if name == sym().comparable => lang.comparable = Some(id),
                Def::Trait(id) if name == sym().describable => lang.describable = Some(id),
                Def::Func(id) => {
                    let slot = match name.as_str() {
                        "panic" => &mut lang.panic,
                        "print" => &mut lang.print,
                        "asset" => &mut lang.asset,
                        "claim" => &mut lang.claim,
                        "in_background" => &mut lang.in_background,
                        "min" => &mut lang.min,
                        "max" => &mut lang.max,
                        "clamp" => &mut lang.clamp,
                        _ => continue,
                    };
                    *slot = Some(id);
                }
                Def::Type(TypeDef::Opaque(id)) if name == sym().image => {
                    lang.image = Some(id);
                }
                Def::Type(TypeDef::Opaque(id)) if name == sym().lanes => {
                    lang.lanes = Some(id);
                }
                Def::Module(id) if name == sym().json => {
                    lang.encode = self.modules[id].func(sym().encode);
                    lang.decode = self.modules[id].func(sym().decode);
                }
                _ => {}
            }
        }
        let opaque = |name: &str| {
            let mut all = self.opaque_decls.iter_enumerated();
            let found =
                all.find(|(_, of)| of.name.as_str() == name && self.modules[of.module].is_std);
            found.map(|(id, _)| id)
        };
        let one_of = |name: &str, path: &str| {
            self.modules.iter().find_map(|module| {
                let found = module.names.get(&Symbol::new(name))?;
                match found.def {
                    Def::Trait(id) if module.is_std && module.path == path => Some(id),
                    _ => None,
                }
            })
        };
        let struct_called = |name: &str| {
            self.modules.iter().find_map(|module| {
                let found = module.names.get(&Symbol::new(name))?;
                match found.def {
                    Def::Type(TypeDef::Struct(id)) if module.is_std => Some(id),
                    _ => None,
                }
            })
        };
        lang.model = struct_called("ModelData");
        lang.media = struct_called("Media");
        lang.binary = one_of("Binary", "core.binary");
        lang.hashed = one_of("Hashed", "core.keys");
        lang.layer = opaque("Layer");
        lang.canvas = opaque("Canvas");
        let mut library = self.modules.iter().filter(|module| module.is_std);
        lang.paint_pixels = library.find_map(|module| module.func(Symbol::new("paint_pixels")));
        let is_wanted = |module: &Module| module.is_std && module.path == ASSET_MEMBERS;
        let mut members = self.modules.iter_enumerated();
        if let Some((id, module)) = members.find(|(_, module)| is_wanted(module)) {
            lang.asset_members = Some(id);
            lang.asset_text = module.func(Symbol::new("text"));
            lang.asset_names = module.func(Symbol::new("names"));
            lang.asset_bytes = module.func(Symbol::new("bytes"));
            lang.asset_value = module.func(Symbol::new("value"));
            lang.asset_opened = module.func(Symbol::new("opened"));
            lang.asset_address = module.func(Symbol::new("asset_address"));
        }
        let mut modules = self.modules.iter();
        if let Some(module) = modules.find(|module| module.is_std && module.path == MARKDOWN) {
            lang.markdown_files = module.func(Symbol::new("files"));
            lang.markdown_found = module.func(Symbol::new("found"));
            lang.markdown_made = module.func(Symbol::new("made"));
        }
        let mut modules = self.modules.iter();
        if let Some(module) = modules.find(|module| module.is_std && module.path == "core.url") {
            lang.url_full = module.func(Symbol::new("full"));
            lang.own_site = module.func(Symbol::new("own_site"));
        }
        let mut modules = self.modules.iter();
        if let Some(module) = modules.find(|module| module.is_std && module.path == "core.feed") {
            lang.feed_write = module.func(Symbol::new("write"));
        }
        let mut modules = self.modules.iter();
        let commands = modules.find(|module| module.is_std && module.path == "core.commands");
        lang.commands = commands.and_then(Commands::of);
        let mut modules = self.modules.iter();
        if let Some(module) = modules.find(|module| module.is_std && module.path == "core.facts") {
            lang.facts_is_open = module.func(Symbol::new("is_open"));
        }
        let mut modules = self.modules.iter();
        if let Some(module) = modules.find(|module| module.is_std && module.path == "core.services")
        {
            lang.storage_save = module.func(Symbol::new("save"));
            lang.storage_load = module.func(Symbol::new("load"));
            lang.http_download = module.func(Symbol::new("download"));
            lang.http_subscribe = module.func(Symbol::new("subscribe"));
            lang.http_upload = module.func(Symbol::new("upload"));
            lang.own_files = module.func(Symbol::new("own_files"));
            lang.own_answer = module.func(Symbol::new("own_answer"));
            lang.own_text = module.func(Symbol::new("own_text"));
            lang.own_bytes = module.func(Symbol::new("own_bytes"));
        }
        members = self.modules.iter_enumerated();
        if let Some((id, module)) = members.find(|(_, module)| module.is_std && module.path == CLI)
        {
            lang.cli = Some(id);
            lang.cli_parse = module.func(Symbol::new("parse"));
            lang.cli_show = module.func(Symbol::new("show"));
            lang.cli_show_alone = module.func(Symbol::new("show_alone"));
        }
        drop(members);
        lang.result = lang.enums.get(&Symbol::new("Result")).copied();
        lang.order = lang.enums.get(&Symbol::new("Order")).copied();
        let style = Symbol::new(mosaic_ir::Lang::MARKDOWN_STYLE);
        let mut modules = self.modules.iter();
        let look = modules.find(|module| module.is_std && module.path == "ui.markdown_look");
        let style_of_texts = look.and_then(|module| match module.names.get(&style)?.def {
            Def::Type(TypeDef::Struct(id)) => Some((style, id)),
            _ => None,
        });
        // Every declaration of the library that a runtime may ask for, in a fixed order.
        let mut enums: Vec<_> = lang.enums.iter().map(|(n, id)| (*n, *id)).collect();
        let mut structs: Vec<_> = lang.structs.iter().map(|(n, id)| (*n, *id)).collect();
        structs.extend(style_of_texts);
        enums.sort_by_key(|(_, id)| *id);
        structs.sort_by_key(|(_, id)| *id);
        self.program.lang = mosaic_ir::Lang { structs, enums };
        self.indexing();
    }

    /// Whether a type is `image`.
    pub fn is_picture(&self, ty: TyId) -> bool {
        matches!(self.kind(ty), Ty::Opaque(id) if Some(self.opaques[*id].0) == self.lang.image)
    }

    /// `image.url`, which is a member of a type and so isn't found by its name.
    pub fn image_url(&mut self) -> Option<FuncId> {
        if self.lang.image_url.is_none() {
            let mut funcs = self.program.funcs.iter_enumerated();
            let found = funcs.find(|(_, func)| {
                matches!(&func.body, FuncBody::Intrinsic(name) if name.as_str() == "image.url")
            });
            self.lang.image_url = found.map(|(id, _)| id);
        }
        self.lang.image_url
    }

    /// Declares what `list[i]` and `map[key]` call. The library can't, because no function there has an index in `[ ]`.
    fn indexing(&mut self) {
        let param = |c: &mut Self, i, name| c.ty(Ty::Param(i, Symbol::new(name)));
        let (item, key, value) = (
            param(self, 0, "T"),
            param(self, 0, "K"),
            param(self, 1, "V"),
        );
        let generic = |name, bounds| GenericParam::written(Symbol::new(name), bounds);
        let list = self.list(item);
        let map = self.ty(Ty::Map(key, value));
        let found = self.optional(value);
        let hashable = vec![(Structural::Hashable.id(), Vec::new())];
        let at = self.made_intrinsic(
            "list.at",
            vec![generic("T", vec![])],
            &[list, TypeTable::INT],
            item,
        );
        let get = self.made_intrinsic(
            "map.get",
            vec![generic("K", hashable), generic("V", vec![])],
            &[map, key],
            found,
        );
        self.lang.list_at = Some(at);
        self.lang.map_get = Some(get);
    }

    fn made_intrinsic(
        &mut self,
        name: &str,
        generics: Vec<GenericParam>,
        params: &[TyId],
        ret: TyId,
    ) -> FuncId {
        let nowhere = Span::new(mosaic_base::FileId(0), 0, 0);
        let info = FuncInfo::made(ModuleId(0), Owner::Made, std::sync::Arc::from([]));
        let id = self.new_func(Symbol::new(name), nowhere, info);
        let func = &mut self.program.funcs[id];
        func.generics = generics;
        func.locals = IndexVec::new();
        for ty in params {
            func.locals.push(Local {
                name: Symbol::EMPTY,
                ty: *ty,
                mutable: false,
                span: nowhere,
            });
        }
        func.params = params.len() as u32;
        func.defaults = vec![None; params.len()];
        func.ret = ret;
        func.body = FuncBody::Intrinsic(Symbol::new(name));
        id
    }
}
