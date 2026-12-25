//! What the language itself knows of its library.

use mosaic_base::{IndexVec, Span, Symbol};
use mosaic_ir::{
    EnumId, FuncBody, FuncId, GenericParam, Local, StructId, TraitId, Ty, TyId, TypeTable,
};

use crate::checker::Checker;
use crate::decl::{
    Def, FuncInfo, Module, ModuleId, OpaqueDeclId, OtherId, Owner, Structural, TypeDef,
};
use crate::hash::Map;
use crate::syms::sym;

/// The module with the members of the function `asset`.
const ASSET_MEMBERS: &str = "core.asset";

/// Modules of the library that a program imports with `std.` before them.
pub(crate) const IMPORTED: [&str; 1] = ["icons.all"];

/// Whether the names of a module of the library are known everywhere. The members of `asset` are found through it.
pub(crate) fn is_known_everywhere(path: &str) -> bool {
    path != ASSET_MEMBERS && !IMPORTED.contains(&path)
}

/// Declarations of the standard library that the language refers to.
#[derive(Default)]
pub(crate) struct Lang {
    pub result: Option<EnumId>,
    pub order: Option<EnumId>,
    pub comparable: Option<TraitId>,
    pub describable: Option<TraitId>,
    pub image: Option<OpaqueDeclId>,
    /// `Lanes<T>`, what most versions of kernels work on.
    pub lanes: Option<OpaqueDeclId>,
    pub asset: Option<FuncId>,
    /// The module of `asset.text` and `asset.names`, which are found through the function `asset`.
    pub asset_members: Option<ModuleId>,
    pub asset_text: Option<FuncId>,
    pub asset_names: Option<FuncId>,
    /// What is behind an effect. It has the name of a component, so only the library itself finds it by its name.
    pub layer: Option<OpaqueDeclId>,
    /// `Canvas`, on which a `draw` paints.
    pub canvas: Option<OpaqueDeclId>,
    /// Paints a shader without a graphics card.
    pub paint_pixels: Option<FuncId>,
    pub panic: Option<FuncId>,
    pub print: Option<FuncId>,
    pub claim: Option<FuncId>,
    pub encode: Option<FuncId>,
    pub decode: Option<FuncId>,
    pub min: Option<FuncId>,
    pub max: Option<FuncId>,
    pub clamp: Option<FuncId>,
    /// The declaration of the arguments that every view takes, `View` in the library. It isn't a component by itself.
    pub every_view: Option<OtherId>,
    /// `list.at`, made here.
    pub list_at: Option<FuncId>,
    /// `map.get`, made here.
    pub map_get: Option<FuncId>,
    /// Style types by name.
    pub enums: Map<Symbol, EnumId>,
    pub structs: Map<Symbol, StructId>,
}

impl Checker<'_> {
    /// Finds what the language itself refers to in the standard library.
    pub fn well_known(&mut self) {
        let entries: Vec<(Symbol, Def)> = self.prelude.iter().map(|(n, e)| (*n, e.def)).collect();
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
        }
        drop(members);
        lang.result = lang.enums.get(&Symbol::new("Result")).copied();
        lang.order = lang.enums.get(&Symbol::new("Order")).copied();
        // Every declaration of the library that a runtime may ask for, in a fixed order.
        let mut enums: Vec<_> = lang.enums.iter().map(|(n, id)| (*n, *id)).collect();
        let mut structs: Vec<_> = lang.structs.iter().map(|(n, id)| (*n, *id)).collect();
        enums.sort_by_key(|(_, id)| *id);
        structs.sort_by_key(|(_, id)| *id);
        self.program.lang = mosaic_ir::Lang { structs, enums };
        self.indexing();
    }

    /// Declares what `list[i]` and `map[key]` call. The library can't, because no function there has an index in `[ ]`.
    fn indexing(&mut self) {
        let param = |c: &mut Self, i, name| c.ty(Ty::Param(i, Symbol::new(name)));
        let (item, key, value) = (
            param(self, 0, "T"),
            param(self, 0, "K"),
            param(self, 1, "V"),
        );
        let generic = |name, bounds| GenericParam {
            name: Symbol::new(name),
            bounds,
        };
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
