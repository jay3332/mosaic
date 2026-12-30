//! Adding and ending owners of a value of any type.

use mosaic_ir::{Ty, TyId};

use super::layout::Repr;
use crate::context::Cx;
use crate::items::{Item, Needs, Op};

/// The address of a place: `&x`, or `x` for `*x`.
pub fn address(place: &str) -> String {
    match place.strip_prefix('*') {
        Some(pointer) => pointer.to_owned(),
        None => format!("&{place}"),
    }
}

/// What a pointer points to: `*x`, or `x` for `&x`.
pub fn pointee(pointer: &str) -> String {
    match pointer.strip_prefix('&') {
        Some(place) if !place.starts_with('(') => place.to_owned(),
        _ => format!("*{pointer}"),
    }
}

impl Cx<'_> {
    /// How a type is written, which then has to be declared.
    pub fn ty(&self, needs: &mut Needs, ty: TyId) -> &str {
        needs.add(Item::Type(self.layouts.base(ty)));
        self.layouts.name(ty)
    }

    /// The type of a parameter: values with owners or many bytes are lent as a pointer.
    pub fn param_ty(&self, needs: &mut Needs, ty: TyId) -> String {
        let by_pointer = self.layouts.get(ty).by_pointer();
        let name = self.ty(needs, ty);
        if by_pointer {
            format!("const {name} *")
        } else {
            format!("{name} ")
        }
    }

    /// The type that a function gives, with a space behind it.
    pub fn result_ty(&self, needs: &mut Needs, ty: TyId) -> String {
        match self.layouts.get(ty).repr {
            Repr::Unit => "void ".into(),
            _ => format!("{} ", self.ty(needs, ty)),
        }
    }

    /// A call that adds an owner to what is in `place`. `None` when nothing in it is counted.
    pub fn keep(&self, needs: &mut Needs, ty: TyId, place: &str) -> Option<String> {
        let layout = self.layouts.get(ty);
        if !layout.counted {
            return None;
        }
        let name = self.ty(needs, ty);
        Some(match &layout.repr {
            Repr::OptPointer(_) | Repr::OptBox(_) => format!("mos_keep_some({place})"),
            Repr::View | Repr::OptView => format!("mos_view_keep({place})"),
            _ if layout.is_pointer() => format!("mos_keep({place})"),
            _ => format!("{name}_keep({})", address(place)),
        })
    }

    /// A call that ends the owner that `place` is.
    pub fn drop(&self, needs: &mut Needs, ty: TyId, place: &str) -> Option<String> {
        let layout = self.layouts.get(ty);
        if !layout.counted {
            return None;
        }
        let name = self.ty(needs, ty);
        Some(match &layout.repr {
            Repr::OptPointer(of) => {
                needs.add(Item::Some(self.layouts.first(*of)));
                format!("{name}_drop_some({place})")
            }
            Repr::OptBox(of) => {
                needs.add(Item::Box(self.layouts.base(*of)));
                format!("{name}_drop_some({place})")
            }
            Repr::View | Repr::OptView => format!("mos_view_drop({place})"),
            _ if layout.is_pointer() => format!("{name}_drop({place})"),
            _ => format!("{name}_drop({})", address(place)),
        })
    }

    /// An expression that gives another owner of what is in `place`.
    pub fn copy(&self, needs: &mut Needs, ty: TyId, place: &str) -> String {
        let layout = self.layouts.get(ty);
        if !layout.counted {
            return place.to_owned();
        }
        let name = self.ty(needs, ty);
        match &layout.repr {
            Repr::OptPointer(of) => {
                needs.add(Item::Some(self.layouts.first(*of)));
                format!("{name}_keep_some({place})")
            }
            Repr::OptBox(of) => {
                needs.add(Item::Box(self.layouts.base(*of)));
                format!("{name}_keep_some({place})")
            }
            Repr::View | Repr::OptView => format!("mos_view_keep({place})"),
            _ if layout.is_pointer() => format!("{name}_keep({place})"),
            _ => format!("{name}_copy({})", address(place)),
        }
    }

    /// Stores an owned value in a place that has one.
    pub fn set(&self, needs: &mut Needs, ty: TyId, place: &str, value: &str) -> String {
        let layout = self.layouts.get(ty);
        if !layout.counted {
            return format!("{place} = {value}");
        }
        let name = self.ty(needs, ty);
        let to = address(place);
        match &layout.repr {
            Repr::OptPointer(of) => {
                needs.add(Item::Some(self.layouts.first(*of)));
                format!("{name}_set_some({to}, {value})")
            }
            Repr::OptBox(of) => {
                needs.add(Item::Box(self.layouts.base(*of)));
                format!("{name}_set_some({to}, {value})")
            }
            Repr::View | Repr::OptView => format!("mos_view_set({to}, {value})"),
            _ => format!("{name}_set({to}, {value})"),
        }
    }

    /// The `mos_type` of a type, as `&…` needs it.
    pub fn kind(&self, needs: &mut Needs, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let base = self.layouts.first(ty);
        match &layout.repr {
            Repr::Str => "mos_strings".into(),
            Repr::Unit | Repr::Nothing | Repr::Bool | Repr::OptBool => "mos_plain1".into(),
            Repr::Case { wide } | Repr::OptCase { wide } => {
                (if *wide { "mos_plain2" } else { "mos_plain1" }).into()
            }
            Repr::Int(int) => format!("mos_plain{}", int.bits() / 8),
            Repr::F32 | Repr::Char | Repr::Color => "mos_plain4".into(),
            Repr::F64 => "mos_plain8".into(),
            _ => {
                needs.add(Item::Kind(base));
                self.kind_name(ty)
            }
        }
    }

    /// The name of a `mos_type` that is made for this program.
    pub(super) fn kind_name(&self, ty: TyId) -> String {
        let layout = self.layouts.get(ty);
        let name = &layout.name;
        match layout.repr {
            Repr::OptPointer(_) | Repr::OptBox(_) | Repr::OptView => format!("{name}_some_type"),
            // `_type` is that of the entries.
            Repr::Map(..) | Repr::Set(_) => format!("{name}_item_type"),
            _ => format!("{name}_type"),
        }
    }

    /// What `KEEP` and `DROP` of the core's macros are for a type: they take a pointer to a value.
    pub fn owner_at(&self, needs: &mut Needs, ty: TyId, op: Op) -> String {
        let layout = self.layouts.get(ty);
        let name = self.ty(needs, ty);
        match (&layout.repr, op) {
            _ if !layout.counted => "MOS_NOTHING".into(),
            (Repr::OptPointer(_) | Repr::OptBox(_), Op::Keep) => "MOS_KEEP_SOME".into(),
            (Repr::Str, Op::Drop) => "MOS_STR_DROP".into(),
            _ if layout.is_pointer() && op == Op::Keep => "MOS_KEEP".into(),
            _ if layout.is_aggregate() && !matches!(layout.repr, Repr::View | Repr::OptView) => {
                format!("{name}_{}", op.name())
            }
            _ => {
                needs.add(Item::At(self.layouts.first(ty), op));
                self.op_at_name(ty, op)
            }
        }
    }

    /// The name of a function that is made to give a macro of the core a pointer.
    pub(super) fn op_at_name(&self, ty: TyId, op: Op) -> String {
        format!("{}_at", self.op_name(ty, op))
    }

    /// `Point_eq`, `List_int_some_eq`, …
    pub(crate) fn op_name(&self, ty: TyId, op: Op) -> String {
        if matches!(op, Op::Read | Op::ReadKey | Op::Unpack)
            && !self.layouts.is_held(ty)
            && let Ty::Refined(id) = self.program.types.get(ty)
        {
            return format!("{}_{}", self.layouts.refined_name(*id), op.name());
        }
        let layout = self.layouts.get(ty);
        let name = match &layout.repr {
            Repr::Case { .. } | Repr::OptCase { .. } => self.case_type_name(ty),
            Repr::OptBool => "bool",
            Repr::Unit | Repr::Nothing => "void",
            _ if matches!(
                op,
                Op::Read
                    | Op::ReadKey
                    | Op::Write
                    | Op::WriteKey
                    | Op::WriteRest
                    | Op::ReadRest
                    | Op::Pack
                    | Op::Unpack
                    | Op::Show
                    | Op::Tell
                    | Op::Numbers
                    | Op::Decode
            ) =>
            {
                self.layouts.own_name(ty)
            }
            _ => &layout.name,
        };
        let some = matches!(
            layout.repr,
            Repr::OptPointer(_)
                | Repr::OptBox(_)
                | Repr::OptCase { .. }
                | Repr::OptBool
                | Repr::OptView
        );
        format!("{name}_{}{}", if some { "some_" } else { "" }, op.name())
    }

    /// The name of an enum without payloads, or of its optional.
    fn case_type_name(&self, ty: TyId) -> &str {
        match self.program.types.get(self.layouts.base(ty)) {
            Ty::Enum(id, _) => self.layouts.enum_name(*id),
            Ty::Optional(of) => self.case_type_name(*of),
            _ => "Theme",
        }
    }
}
