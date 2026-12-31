//! Which types stand in JSON in a way of their own, and [reading](tape) a text of JSON.
//!
//! They are types of the standard library, found by [`Lang`](crate::Lang).

pub mod tape;

/// The function of the library with the names of a type's fields. [`crate::mono`] puts a text in its place, so no backend knows of it.
pub const FIELD_NAMES: &str = "field_names";

use crate::{EnumId, Field, Program, StructId, Ty, TyId};

/// How values of a type stand in JSON.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum JsonForm {
    /// By their fields or cases, as all others.
    Parts,
    /// `Json`: the value itself. The cases are those of [`JsonCase`].
    Any,
    /// A text such as `2026-12-25T09:30:00.250Z`, which `instant_iso` and `parse_instant` of [`const_intrinsics`](crate::const_intrinsics)
    /// define.
    Instant,
    /// A text such as `2026-12-25`: `date_iso`, `parse_date`.
    Date,
    /// A text such as `09:30:00`: `time_iso`, `parse_time`.
    Time,
    /// `Rest`: an object with the names that its only field holds, a map from texts to `Json`. As a field of a struct, it can be more than that:
    /// [`JsonForms::rest_of`].
    Rest,
}

impl JsonForm {
    /// What a text that isn't one of these should have been. All runtimes say the same.
    pub fn expected(self) -> &'static str {
        match self {
            Self::Instant => "expected a moment such as 2026-12-25T09:30:00.250Z",
            Self::Date => "expected a day such as 2026-12-25",
            Self::Time => "expected a time such as 09:30:00",
            Self::Parts | Self::Any | Self::Rest => "expected another value",
        }
    }
}

/// The cases of `Json`, in their order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[allow(missing_docs)]
pub enum JsonCase {
    Null,
    Bool,
    Number,
    Text,
    List,
    Object,
}

/// The types of a program that aren't [`JsonForm::Parts`].
#[derive(Clone, Copy, Default, Debug)]
pub struct JsonForms {
    any: Option<EnumId>,
    instant: Option<StructId>,
    date: Option<StructId>,
    time: Option<StructId>,
    rest: Option<StructId>,
}

impl JsonForms {
    /// Finds them.
    pub fn of(program: &Program) -> Self {
        let find = |wanted: &str| {
            let mut all = program.lang.structs.iter();
            all.find(|(name, _)| name.as_str() == wanted)
                .map(|(_, id)| *id)
        };
        let any = program.lang.enums.iter();
        Self {
            any: any
                .filter(|(name, _)| name.as_str() == "Json")
                .map(|(_, id)| *id)
                .next(),
            instant: find("Instant"),
            date: find("Date"),
            time: find("Time"),
            rest: find("Rest"),
        }
    }

    /// Whether a field of a struct is left out when it is `none`. If it has another default, reading would give that, so `null` is written.
    /// For a `Json?` this would be a `.null`.
    pub fn leaves_out_none(&self, program: &Program, field: &Field) -> bool {
        let base = |mut ty: TyId| loop {
            match program.types.get(ty) {
                Ty::Refined(id) => ty = program.refined[*id].base,
                ty => return ty,
            }
        };
        let Ty::Optional(inner) = base(field.ty) else {
            return false;
        };
        !field.has_other_default || self.form(base(*inner)) == JsonForm::Any
    }

    /// The field of a struct with the entries that no other field has, which stand beside those of the struct: the first one with the type `Rest`.
    ///
    /// The checker allows no second one. Where a field has the type of a type parameter it can't know, and then the others are fields as all are.
    pub fn rest_of(&self, program: &Program, of: StructId) -> Option<usize> {
        // Most programs have none.
        self.rest?;
        let mut fields = program.structs[of].fields.iter();
        fields.position(|field| self.form(program.types.get(field.ty)) == JsonForm::Rest)
    }

    /// The names that `json.encode` writes for the fields of this type, with commas between them. Only structs have any.
    pub fn field_names(&self, program: &Program, ty: &Ty) -> String {
        let Ty::Struct(id, _) = ty else {
            return String::new();
        };
        if self.form(ty) != JsonForm::Parts {
            return String::new();
        }
        let rest = self.rest_of(program, *id);
        let fields = program.structs[*id].fields.iter().enumerate();
        let names = fields.filter(|(at, _)| Some(*at) != rest);
        names
            .map(|(_, field)| field.name.as_str())
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Whether this struct is `Rest`.
    pub fn is_rest(&self, id: StructId) -> bool {
        self.rest == Some(id)
    }

    /// How values of a type stand in JSON.
    pub fn form(&self, ty: &Ty) -> JsonForm {
        match ty {
            Ty::Enum(id, _) if self.any == Some(*id) => JsonForm::Any,
            Ty::Struct(id, _) => match Some(*id) {
                id if id == self.instant => JsonForm::Instant,
                id if id == self.date => JsonForm::Date,
                id if id == self.time => JsonForm::Time,
                id if id == self.rest => JsonForm::Rest,
                _ => JsonForm::Parts,
            },
            _ => JsonForm::Parts,
        }
    }
}
