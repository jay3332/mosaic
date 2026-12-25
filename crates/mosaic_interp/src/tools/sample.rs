//! Values for properties that nobody has given: made from types and names, and always the same.

use mosaic_base::Symbol;
use mosaic_ir::{Dim, IntTy, Ty, TyId};
use mosaic_scene::Str;

use crate::Runtime;
use crate::data::{Data, Kept};

/// How deep values may be in each other. What needs more has no sample.
const DEEPEST: usize = 6;

const PEOPLE: [&str; 3] = ["Ana de Vries", "Ben Okafor", "Chen Li"];
const TITLES: [&str; 3] = ["Quarterly report", "Team lunch", "New ideas"];
const TEXTS: [&str; 3] = [
    "The first draft is ready to read.",
    "Everyone brings something to share.",
    "Write down whatever comes to mind.",
];

/// A value of a type for something with a name. Nothing if there is no way to make one up, as for functions.
pub fn sample(runtime: &mut Runtime, ty: TyId, name: &str) -> Option<Data> {
    make(runtime, ty, name, 0, 0)
}

/// `nth` is the place in a list, so that its items are different.
fn make(runtime: &mut Runtime, ty: TyId, name: &str, nth: usize, depth: usize) -> Option<Data> {
    if depth > DEEPEST {
        return None;
    }
    let program = runtime.program.clone();
    let mut inner = |ty: TyId, name: &str, nth: usize| make(runtime, ty, name, nth, depth + 1);
    Some(match program.types.get(ty) {
        Ty::Bool => Data::Bool(false),
        Ty::Char => Data::Char(char::from(b'a' + nth as u8 % 26)),
        Ty::Str => Data::Str(Str::new(&text(name, nth))),
        Ty::Color => Data::Color([0x3b82_f6ff, 0x10b9_81ff, 0xf59e_0bff][nth % 3]),
        Ty::Int(IntTy::U64) => Data::UInt64(number(name, nth) as u64),
        Ty::Int(_) => Data::Int(number(name, nth)),
        Ty::Float | Ty::Float32 => Data::Float(0.5),
        Ty::Dim(Dim::Bytes) => Data::Int(2048),
        Ty::Dim(dim) => Data::Float(match dim {
            Dim::Px => 100.0,
            Dim::Deg => 45.0,
            Dim::Duration => 1000.0,
            Dim::Ratio => 0.5,
            _ => 1.0,
        }),
        Ty::Optional(_) => Data::None,
        Ty::Tuple(types) => Data::Tuple(
            types
                .iter()
                .map(|ty| inner(*ty, name, nth))
                .collect::<Option<_>>()?,
        ),
        Ty::List(item) if matches!(program.types.get(*item), Ty::Int(IntTy::U8)) => {
            Data::Bytes(vec![1, 2, 3])
        }
        Ty::List(item) => {
            let one = name.strip_suffix('s').unwrap_or(name);
            let items: Option<Vec<_>> = (0..3).map(|nth| inner(*item, one, nth)).collect();
            // A type that is inside of itself ends somewhere.
            Data::List(items.unwrap_or_default())
        }
        Ty::Set(item) => {
            let mut items: Vec<Data> = Vec::new();
            for item in (0..3).filter_map(|nth| inner(*item, name, nth)) {
                if !items.contains(&item) {
                    items.push(item);
                }
            }
            Data::Set(items)
        }
        Ty::Map(key, item) => {
            let entry = inner(*key, name, 0).zip(inner(*item, name, 0));
            Data::Map(entry.into_iter().collect())
        }
        Ty::Struct(id, _) => {
            let decl = &program.structs[*id];
            // The others have a default.
            let needed = decl.fields.iter().filter(|field| field.default.is_none());
            let in_struct = |field: Symbol| match field.as_str() {
                "name" if name.is_empty() => decl.name.to_string(),
                field => field.to_owned(),
            };
            let fields = needed
                .map(|field| Some((field.name, inner(field.ty, &in_struct(field.name), nth)?)));
            Data::Struct(decl.name, fields.collect::<Option<_>>()?)
        }
        Ty::Enum(id, _) => {
            let decl = &program.enums[*id];
            let mut order: Vec<usize> = (0..decl.cases.len()).collect();
            // Cases without values first, and different ones in a list.
            order.sort_by_key(|at| decl.cases[*at].payload.len());
            let plain = decl
                .cases
                .iter()
                .filter(|case| case.payload.is_empty())
                .count();
            order[..plain].rotate_left(nth % plain.max(1));
            order.into_iter().find_map(|at| {
                let case = &decl.cases[at];
                let parts = case.payload.iter().map(|(field, ty)| {
                    let field = field.map_or_else(|| name.to_owned(), |field| field.to_string());
                    inner(*ty, &field, nth)
                });
                Some(Data::Enum(
                    decl.name,
                    case.name,
                    parts.collect::<Option<_>>()?,
                ))
            })?
        }
        Ty::Refined(id) => {
            let first = inner(program.refined[*id].base, name, nth)?;
            let mut others = vec![first.clone()];
            match first {
                Data::Int(_) => others.extend([1, 0, 10, 50, 100, -1, 1000].map(Data::Int)),
                Data::Float(_) => others.extend([1.0, 0.0, 10.0, 100.0, -1.0].map(Data::Float)),
                Data::Str(_) => others.extend(
                    [
                        "a",
                        "",
                        "Sample",
                        "ana@example.com",
                        "https://example.com",
                        "2024-05-01",
                        "1",
                    ]
                    .map(|text| Data::Str(Str::new(text))),
                ),
                _ => {}
            }
            others
                .into_iter()
                .find(|value| runtime.value_of(ty, value).is_ok())?
        }
        Ty::Opaque(id) => match program.opaques[*id].name.as_str() {
            "image" => Data::Image(Kept::Url(Str::new("https://example.com/sample.png"))),
            "Theme" => Data::Theme(program.themes.iter().next()?.name, None),
            _ => return None,
        },
        _ => return None,
    })
}

fn number(name: &str, nth: usize) -> i64 {
    let nth = nth as i64;
    match name {
        "id" | "index" | "level" | "page" => nth + 1,
        name if name.starts_with("max") => 10,
        name if name.starts_with("min") => 0,
        name if name.contains("year") => 2024 + nth,
        _ => 3 + nth,
    }
}

fn text(name: &str, nth: usize) -> String {
    let lower = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let person = PEOPLE[nth % PEOPLE.len()];
    let first = person.split(' ').next().unwrap_or(person).to_lowercase();
    if has(&["email", "mail"]) {
        format!("{first}@example.com")
    } else if has(&["url", "href", "link"]) {
        format!("https://example.com/{first}")
    } else if has(&["phone"]) {
        format!("+31 20 555 01{:02}", nth % 100)
    } else if has(&["name", "author", "user", "person"]) {
        person.to_owned()
    } else if has(&["id", "key", "slug"]) && lower.len() <= 7 {
        format!("{lower}-{}", nth + 1)
    } else if has(&["title", "heading", "subject", "item"]) {
        TITLES[nth % TITLES.len()].to_owned()
    } else if has(&[
        "text",
        "description",
        "body",
        "message",
        "note",
        "detail",
        "summary",
        "content",
    ]) {
        TEXTS[nth % TEXTS.len()].to_owned()
    } else {
        // `button_label` is "Button label".
        let words = name.replace('_', " ");
        let mut letters = words.chars();
        let first = letters.next().map(|c| c.to_uppercase().collect::<String>());
        let words = first.unwrap_or_default() + letters.as_str();
        match nth {
            0 => words,
            nth => format!("{words} {}", nth + 1),
        }
    }
}
