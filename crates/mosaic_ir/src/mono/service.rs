//! Instances of the generic functions of services.

use std::collections::HashMap;

use mosaic_base::Span;

use super::{Args, Mono};
use crate::{CompId, Expr, FuncId, Implements, Program, Service, ServiceId, Ty, TyId};

/// Which instances are needed, and who has to have them.
#[derive(Default)]
pub(super) struct Generic {
    asked: Vec<Asked>,
    /// Their places among the functions of the new service.
    places: HashMap<(ServiceId, u32, Vec<TyId>), u32>,
    offers: Vec<Offer>,
}

/// An instance that something calls.
struct Asked {
    service: ServiceId,
    /// Which function of the old service it is an instance of.
    method: u32,
    params: Vec<TyId>,
    at: Span,
}

/// Has a function for each function of a service.
struct Offer {
    service: ServiceId,
    /// Those of the old program.
    methods: Vec<FuncId>,
    /// The type arguments of the component.
    params: Vec<TyId>,
    place: Place,
    /// So many of [`Generic::asked`] have been looked at.
    seen: usize,
}

#[derive(Clone, Copy)]
enum Place {
    Service(ServiceId),
    Comp(CompId),
}

/// Which functions of a service have type parameters of their own.
fn is_generic(program: &Program, service: ServiceId) -> Vec<bool> {
    let methods = &program.services[service].methods;
    (methods.iter())
        .map(|func| !program.funcs[*func].generics.is_empty())
        .collect()
}

/// Leaves only the functions that aren't generic.
fn keep_plain(methods: &mut Vec<FuncId>, is_generic: &[bool]) {
    let mut is_generic = is_generic.iter();
    methods.retain(|_| !is_generic.next().copied().unwrap_or(false));
}

impl Mono<'_> {
    /// Notes the generic functions of a service, and leaves only the others in its copy.
    pub(super) fn offer_in_service(&mut self, old: ServiceId, new: ServiceId, copy: &mut Service) {
        self.offer(old, &mut copy.methods, Vec::new(), Place::Service(new));
    }

    /// The same for a component that implements a service.
    pub(super) fn offer_in_comp(&mut self, copy: &mut Implements, new: CompId, args: &Args) {
        let params = args.params.clone();
        self.offer(copy.service, &mut copy.methods, params, Place::Comp(new));
    }

    fn offer(
        &mut self,
        service: ServiceId,
        methods: &mut Vec<FuncId>,
        params: Vec<TyId>,
        place: Place,
    ) {
        let is_generic = is_generic(&self.old, service);
        if !is_generic.contains(&true) {
            return;
        }
        self.generic.offers.push(Offer {
            service,
            methods: methods.clone(),
            params,
            place,
            seen: 0,
        });
        keep_plain(methods, &is_generic);
    }

    /// Gives every service and implementation the instances that something calls. Whether there were new ones.
    pub(super) fn give_instances(&mut self) -> bool {
        let mut offers = std::mem::take(&mut self.generic.offers);
        let mut is_new = false;
        for offer in &mut offers {
            // Asking for a copy doesn't make it, so nothing new is asked for in here.
            while let Some(asked) = self.generic.asked.get(offer.seen) {
                offer.seen += 1;
                if asked.service != offer.service {
                    continue;
                }
                let args = Args {
                    params: [&offer.params[..], &asked.params].concat(),
                    self_ty: None,
                };
                let (func, at) = (offer.methods[asked.method as usize], asked.at);
                let func = self.func_id(func, &args, at);
                match offer.place {
                    Place::Service(id) => self.new.services[id].methods.push(func),
                    Place::Comp(id) => {
                        let implements = self.new.comps[id].implements.as_mut();
                        implements.expect("it has offered").methods.push(func);
                    }
                }
                is_new = true;
            }
        }
        self.generic.offers = offers;
        is_new
    }

    /// The place among the functions of the new service for a call whose values and result are those of the new program already.
    pub(super) fn method_of_service(
        &mut self,
        service: ServiceId,
        method: u32,
        values: &[Expr],
        result: TyId,
        at: Span,
    ) -> u32 {
        let is_generic = is_generic(&self.old, service);
        let plain = |end: usize| is_generic[..end].iter().filter(|is| !**is).count() as u32;
        let index = method as usize;
        if !is_generic[index] {
            return plain(index);
        }
        let func = &self.old.funcs[self.old.services[service].methods[index]];
        let (name, count, ret) = (func.name, func.generics.len(), func.ret);
        let result = match self.new.types.get(result) {
            Ty::Task(result) if func.is_async => *result,
            _ => result,
        };
        let patterns: Vec<TyId> = func.locals.iter().map(|local| local.ty).collect();
        let mut bound = vec![None; count];
        for (pattern, value) in patterns.into_iter().zip(values) {
            self.unify(pattern, value.ty, &mut bound);
        }
        self.unify(ret, result, &mut bound);
        let Some(params) = bound.into_iter().collect::<Option<Vec<TyId>>>() else {
            self.fail(mosaic_base::Diagnostic::error(
                "generic.missing",
                at,
                format!("Neither the arguments nor the result of `{name}` say what its type arguments are."),
            ));
            return 0;
        };
        let key = (service, method, params);
        if let Some(place) = self.generic.places.get(&key) {
            return *place;
        }
        let others = self.generic.asked.iter().filter(|a| a.service == service);
        let place = plain(is_generic.len()) + others.count() as u32;
        self.generic.asked.push(Asked {
            service,
            method,
            params: key.2.clone(),
            at,
        });
        self.generic.places.insert(key, place);
        place
    }
}
