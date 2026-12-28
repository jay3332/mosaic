//! Where the parts of a list wait until their number is known, so that every list in the tree is allocated once and
//! holds exactly what it needs.

use super::Parser;
use crate::ast::{
    AnnotationPart, Arg, Arm, CasePart, Expr, Ident, ImportName, Param, Pattern, Stmt, StrPart,
    Type,
};

/// Something the tree has lists of.
pub(super) trait Pooled: Sized {
    fn pool(pools: &mut Pools) -> &mut Vec<Self>;
}

macro_rules! pools {
    ($($field:ident: $type:ty,)*) => {
        /// One stack for each type. A list being read owns what lies above the length it started with.
        #[derive(Default)]
        pub(super) struct Pools {
            $($field: Vec<$type>,)*
        }

        $(impl Pooled for $type {
            #[inline]
            fn pool(pools: &mut Pools) -> &mut Vec<Self> {
                &mut pools.$field
            }
        })*
    };
}

pools! {
    annotations: AnnotationPart,
    args: Arg,
    arms: Arm,
    exprs: Expr,
    entries: (Expr, Expr),
    given: (Ident, Option<Expr>),
    imports: ImportName,
    names: Ident,
    params: Param,
    parts: StrPart,
    patterns: Pattern,
    payloads: CasePart,
    stmts: Stmt,
    types: Type,
    units: (),
}

impl Parser<'_> {
    /// Starts a list; [`Self::take_from`] ends it.
    #[inline]
    pub(super) fn pool<T: Pooled>(&mut self) -> &mut Vec<T> {
        T::pool(&mut self.pools)
    }

    /// Takes what was added to a pool since it held `start` values.
    #[inline]
    pub(super) fn take_from<T: Pooled>(&mut self, start: usize) -> Vec<T> {
        let pool = self.pool::<T>();
        if pool.len() == start {
            return Vec::new();
        }
        pool.drain(start..).collect()
    }
}
