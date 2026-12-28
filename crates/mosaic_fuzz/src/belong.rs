//! What belongs to a trait, and what is known of a type because of its traits.

use std::rc::Rc;

use crate::ast::*;
use crate::make::expr::unify;

impl Program {
    /// The bounds of a type parameter.
    pub fn asked(&self, id: Id) -> Vec<Ask> {
        if let Some((_, asks)) = self.asks.iter().find(|(of, _)| *of == id) {
            return asks.clone();
        }
        let generics = self.funcs.iter().flat_map(|func| &func.generics);
        generics
            .filter(|(of, _)| *of == id)
            .filter_map(|(_, bound)| *bound)
            .map(Ask::plain)
            .collect()
    }

    /// Everything that is known of a type that only generic code knows: its bounds, and the traits above them.
    pub fn known(&self, ty: &Type) -> Vec<Ask> {
        let mut all = match ty {
            Type::Param(id) => self.asked(*id),
            Type::Of(on, id) => {
                let declared = self.traits.iter().flat_map(|of| &of.types);
                let mut all: Vec<Ask> = declared
                    .filter(|(name, _)| name == id)
                    .flat_map(|(_, asks)| asks.iter().cloned())
                    .collect();
                for (name, known) in self.known(on).into_iter().flat_map(|ask| ask.types) {
                    if let (true, Known::Has(more)) = (name == *id, known) {
                        all.extend(more);
                    }
                }
                all
            }
            _ => return Vec::new(),
        };
        let mut at = 0;
        while let Some(ask) = all.get(at) {
            if let Bound::Trait(of) = ask.of {
                for above in &self.traits[of].above {
                    if !all.contains(above) {
                        all.push(above.clone());
                    }
                }
            }
            at += 1;
        }
        all
    }

    /// The traits that a type with this one has, too.
    pub fn known_above(&self, of: usize) -> Vec<usize> {
        let mut all = vec![of];
        let mut at = 0;
        while let Some(of) = all.get(at) {
            for ask in &self.traits[*of].above {
                if let Bound::Trait(above) = ask.of {
                    all.push(above);
                }
            }
            at += 1;
        }
        all.split_off(1)
    }

    /// Whether a type parameter is what another one's bound says: the `K` of `<K, S: Source<Item = K>>`.
    pub fn is_pinned(&self, id: Id) -> bool {
        let mut said = self
            .asks
            .iter()
            .flat_map(|(_, asks)| asks)
            .flat_map(|ask| &ask.types);
        said.any(|(_, known)| *known == Known::Is(Type::Param(id)))
    }

    /// Whether a type has a trait of the program.
    pub fn has_trait(&self, ty: &Type, of: usize) -> bool {
        if ty.is_open() {
            return (self.known(ty).iter()).any(|ask| ask.of == Bound::Trait(of));
        }
        self.impls.iter().any(|i| {
            let mut found = Vec::new();
            i.of == Bound::Trait(of)
                && unify(&i.ty, ty, &i.params, &mut found)
                && found.iter().all(|(id, ty)| {
                    self.asked(*id).iter().all(|ask| match ask.of {
                        Bound::Trait(of) => self.has_trait(ty, of),
                        _ => true,
                    })
                })
        })
    }

    /// The type with what is known for each `T.Item` in it.
    pub fn settled(&self, ty: &Type) -> Type {
        if !ty.any(&|t| matches!(t, Type::Of(..))) {
            return ty.clone();
        }
        let on = |t: &Rc<Type>| Rc::new(self.settled(t));
        let all = |ts: &[Type]| ts.iter().map(|t| self.settled(t)).collect();
        match ty {
            Type::Of(t, id) => {
                let t = self.settled(t);
                match self.given(&t, *id) {
                    Some(ty) => ty,
                    None => Type::Of(Rc::new(t), *id),
                }
            }
            Type::Optional(t) => Type::Optional(on(t)),
            Type::List(t) => Type::List(on(t)),
            Type::Set(t) => Type::Set(on(t)),
            Type::Map(k, v) => Type::Map(on(k), on(v)),
            Type::Tuple(ts) => Type::Tuple(all(ts)),
            Type::Func(ts, r) => Type::Func(all(ts), on(r)),
            Type::Named(def, ts) => Type::Named(*def, all(ts)),
            _ => ty.clone(),
        }
    }

    /// The type with other types for its parameters, and then with what is known for each `T.Item`.
    pub fn filled(&self, ty: &Type, given: &[(Id, Type)]) -> Type {
        self.settled(&ty.with(given))
    }

    /// What a type gives for the type of a trait, if that is known.
    fn given(&self, on: &Type, id: Id) -> Option<Type> {
        if on.is_open() {
            let mut said = self.known(on).into_iter().flat_map(|ask| ask.types);
            return said.find_map(|(name, known)| match known {
                Known::Is(ty) if name == id => Some(self.settled(&ty)),
                _ => None,
            });
        }
        self.impls.iter().find_map(|i| {
            let (_, given) = i.types.iter().find(|(name, _)| *name == id)?;
            let mut found = Vec::new();
            unify(&i.ty, on, &i.params, &mut found).then(|| self.filled(given, &found))
        })
    }
}
