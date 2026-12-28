//! Types of values in shaders. Unlike types of the language, they say how many items a list has.

use std::collections::HashMap;

use mosaic_ir::{IntTy, StructId};

use crate::Type;

/// The type of a value in a shader.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Shape {
    /// Something that can't be there, which has been reported.
    Error,
    /// There is no value, because what would give it leaves.
    Never,
    Void,
    Bool,
    Int(IntTy),
    Float,
    Color,
    /// An enum without payloads.
    Case,
    /// What is behind an effect. There is only one, so the value says nothing.
    Layer,
    /// A picture to read, as its number among those that a shader gets.
    Picture,
    /// A list of any length in the memory of the card, by its number in [`Shapes`]. The value says nothing.
    Buffer(u32),
    /// A structure, by its number in [`Shapes`].
    Made(u32),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Kind {
    /// The struct says which one it is, because two with the same fields are different types.
    Struct(Option<StructId>, Vec<Shape>),
    List(Shape, u32),
}

pub(crate) struct Made {
    pub name: String,
    pub kind: Kind,
    /// Names of fields.
    pub fields: Vec<String>,
}

/// Every structure of a shader. Each comes after those that it contains.
#[derive(Default)]
pub(crate) struct Shapes {
    pub made: Vec<Made>,
    /// The items of lists in the memory of the card.
    pub buffers: Vec<Shape>,
    numbers: HashMap<Kind, u32>,
}

/// A name with only what every language allows. Something with a number has to follow, so that it is no reserved word.
pub(crate) fn plain(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        let c = if c.is_ascii_alphanumeric() { c } else { '_' };
        // GLSL reserves names with two underscores after each other.
        if c != '_' || !(out.is_empty() || out.ends_with('_')) {
            out.push(c);
        }
    }
    let out = out.trim_end_matches('_');
    // What GLSL and WebGL keep for themselves, and what stands for a function of the language in the helpers.
    let first = out.split('_').next().unwrap_or(out);
    if first.is_empty()
        || first.starts_with(|c: char| c.is_ascii_digit())
        || matches!(first, "gl" | "webgl" | "native")
    {
        format!("v{out}")
    } else {
        out.into()
    }
}

impl Shapes {
    fn add(
        &mut self,
        kind: Kind,
        name: impl FnOnce(usize) -> String,
        fields: Vec<String>,
    ) -> Shape {
        if let Some(number) = self.numbers.get(&kind) {
            return Shape::Made(*number);
        }
        let number = self.made.len();
        self.made.push(Made {
            name: name(number),
            kind: kind.clone(),
            fields,
        });
        self.numbers.insert(kind, number as u32);
        Shape::Made(number as u32)
    }

    pub fn strukt(&mut self, id: StructId, name: &str, fields: Vec<(&str, Shape)>) -> Shape {
        let names = fields.iter().enumerate();
        let names = names
            .map(|(i, (name, _))| format!("{}_{i}", plain(name)))
            .collect();
        let shapes = fields.iter().map(|(_, shape)| *shape).collect();
        let name = plain(name);
        self.add(
            Kind::Struct(Some(id), shapes),
            |n| format!("S{n}_{name}"),
            names,
        )
    }

    pub fn tuple(&mut self, parts: Vec<Shape>) -> Shape {
        let names = (0..parts.len()).map(|i| format!("p_{i}")).collect();
        self.add(Kind::Struct(None, parts), |n| format!("T{n}"), names)
    }

    pub fn list(&mut self, item: Shape, count: u32) -> Shape {
        self.add(Kind::List(item, count), |n| format!("L{n}"), Vec::new())
    }

    pub fn buffer(&mut self, item: Shape) -> Shape {
        self.buffers.push(item);
        Shape::Buffer(self.buffers.len() as u32 - 1)
    }

    pub fn get(&self, shape: Shape) -> Option<&Made> {
        match shape {
            Shape::Made(number) => Some(&self.made[number as usize]),
            _ => None,
        }
    }

    /// The item and count of a list.
    pub fn as_list(&self, shape: Shape) -> Option<(Shape, u32)> {
        match self.get(shape)?.kind {
            Kind::List(item, count) => Some((item, count)),
            Kind::Struct(..) => None,
        }
    }

    /// The name and shape of a field.
    pub fn field(&self, shape: Shape, index: u32) -> Option<(&str, Shape)> {
        let made = self.get(shape)?;
        match &made.kind {
            Kind::Struct(_, shapes) => {
                let index = index as usize;
                Some((made.fields.get(index)?, *shapes.get(index)?))
            }
            Kind::List(..) => None,
        }
    }

    pub fn has_list(&self, shape: Shape) -> bool {
        match self.get(shape).map(|made| &made.kind) {
            Some(Kind::List(..)) => true,
            Some(Kind::Struct(_, parts)) => parts.iter().any(|part| self.has_list(*part)),
            None => false,
        }
    }

    /// Whether it is or has something of which only the place is known: a list in the memory of the card, or a picture.
    pub fn has_reference(&self, shape: Shape) -> bool {
        match self.get(shape).map(|made| &made.kind) {
            Some(Kind::Struct(_, parts)) => parts.iter().any(|part| self.has_reference(*part)),
            Some(Kind::List(item, _)) => self.has_reference(*item),
            None => matches!(shape, Shape::Buffer(_) | Shape::Picture),
        }
    }

    /// What it is called in the dialect.
    pub fn name(&self, shape: Shape) -> &str {
        match shape {
            Shape::Error | Shape::Never | Shape::Void => "void",
            Shape::Bool => "bool",
            Shape::Int(IntTy::U32)
            | Shape::Color
            | Shape::Case
            | Shape::Layer
            | Shape::Picture
            | Shape::Buffer(_) => "uint",
            Shape::Int(_) => "int",
            Shape::Float => "float",
            Shape::Made(number) => &self.made[number as usize].name,
        }
    }

    /// The value in which everything is zero.
    pub fn zero(&self, shape: Shape) -> String {
        match shape {
            Shape::Error | Shape::Never | Shape::Void => String::new(),
            Shape::Bool => "false".into(),
            Shape::Int(IntTy::U32)
            | Shape::Color
            | Shape::Case
            | Shape::Layer
            | Shape::Picture
            | Shape::Buffer(_) => "0u".into(),
            Shape::Int(_) => "0".into(),
            Shape::Float => "0.0".into(),
            Shape::Made(number) => {
                let made = &self.made[number as usize];
                let parts: Vec<_> = match &made.kind {
                    Kind::Struct(_, shapes) => shapes.iter().map(|s| self.zero(*s)).collect(),
                    Kind::List(item, _) => vec![self.zero(*item)],
                };
                format!("make_{}({})", made.name, parts.join(", "))
            }
        }
    }

    /// Declarations of all structures, in the dialect. With `apart`, they are only for GLSL: see [`Self::aparts`].
    pub fn types(&self, apart: bool) -> String {
        let (mut out, more, aparts) = if apart {
            let head = "#ifndef mo_more\n#define mo_more 0\n#define mo_apart(x) x\n#endif\n";
            (head.to_owned(), " + mo_more", self.aparts())
        } else {
            Default::default()
        };
        for made in &self.made {
            out += &format!("struct {} {{\n", made.name);
            match &made.kind {
                Kind::Struct(_, shapes) => {
                    for (name, shape) in made.fields.iter().zip(shapes) {
                        out += &format!("{} {name};\n", self.name(*shape));
                    }
                    if shapes.is_empty() {
                        // Not every language has structures with nothing in them.
                        out += "int nothing;\n";
                    }
                }
                // The same goes for arrays.
                Kind::List(item, count) => {
                    let count = (*count).max(1);
                    out += &format!("{} at[{count}{more}];\n", self.name(*item));
                }
            }
            out += "};\n";
        }
        out + &aparts
    }

    /// Functions `mo_apart` that give a copy of a list which can't be taken for the list.
    ///
    /// After `b = a`, the compiler of Mesa 23.1.0 to 26.1.4 reads `a` in place of `b`, also when `a` has changed since
    /// (`nir_opt_copy_prop_vars`, repaired in 26.1.5 and 26.2.0). It also finds out that `b` is a copy of `a` if that was done item by item. So
    /// whoever compiles GLSL with one of these versions defines `mo_more` as 1 before it. Each list has one more item then, with something else in
    /// each copy, and no loop that copies items reaches it. For everybody else, `mo_apart(a)` is `a`.
    fn aparts(&self) -> String {
        let mut out = String::from("#if mo_more == 1\n");
        for (number, made) in self.made.iter().enumerate() {
            if !self.has_list(Shape::Made(number as u32)) {
                continue;
            }
            let name = &made.name;
            out += &format!("{name} mo_apart({name} x) {{\n");
            match &made.kind {
                Kind::Struct(_, shapes) => {
                    let fields = made.fields.iter().zip(shapes);
                    for (field, _) in fields.filter(|(_, shape)| self.has_list(**shape)) {
                        out += &format!("x.{field} = mo_apart(x.{field});\n");
                    }
                }
                Kind::List(item, count) => {
                    let count = (*count).max(1);
                    if self.has_list(*item) {
                        out += &format!(
                            "for (int i = 0; i < {count}; i++) {{ x.at[i] = mo_apart(x.at[i]); }}\n"
                        );
                    }
                    out += &format!("x.at[{count}] = x.at[0];\n");
                }
            }
            out += "return x;\n}\n";
        }
        out + "#endif\n"
    }

    /// Functions that make structures, in the dialect.
    pub fn makers(&self) -> String {
        let mut out = String::new();
        for made in &self.made {
            let name = &made.name;
            match &made.kind {
                Kind::Struct(_, shapes) => {
                    let fields = || made.fields.iter().zip(shapes);
                    let params: Vec<_> = fields()
                        .map(|(field, shape)| format!("{} {field}", self.name(*shape)))
                        .collect();
                    out += &format!("{name} make_{name}({}) {{\n{name} r;\n", params.join(", "));
                    for (field, _) in fields() {
                        out += &format!("r.{field} = {field};\n");
                    }
                    if shapes.is_empty() {
                        out += "r.nothing = 0;\n";
                    }
                }
                Kind::List(item, count) => {
                    out += &format!(
                        "{name} make_{name}({} item) {{\n{name} r;\nfor (int i = 0; i < {}; i++) {{ r.at[i] = item; }}\n",
                        self.name(*item),
                        (*count).max(1)
                    );
                }
            }
            out += "return r;\n}\n";
        }
        out
    }

    /// For people who write entry points.
    pub fn public(&self, shape: Shape) -> Type {
        match shape {
            Shape::Error | Shape::Never | Shape::Void => Type::Void,
            Shape::Bool => Type::Bool,
            Shape::Int(ty) => Type::Int(ty),
            Shape::Float => Type::Float,
            Shape::Color => Type::Color,
            Shape::Case => Type::Case,
            Shape::Layer => Type::Layer,
            Shape::Picture => Type::Picture,
            Shape::Buffer(number) => Type::Buffer {
                item: Box::new(self.public(self.buffers[number as usize])),
            },
            Shape::Made(number) => {
                let made = &self.made[number as usize];
                let name = made.name.clone();
                match &made.kind {
                    Kind::Struct(_, shapes) => Type::Struct {
                        name,
                        fields: made
                            .fields
                            .iter()
                            .cloned()
                            .zip(shapes.iter().map(|s| self.public(*s)))
                            .collect(),
                    },
                    Kind::List(item, count) => Type::List {
                        name,
                        item: Box::new(self.public(*item)),
                        count: *count,
                    },
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        for (name, expected) in [
            ("total", "total"),
            ("Pair<int, string>", "Pair_int_string"),
            ("a__b_", "a_b"),
            ("gl_x", "vgl_x"),
            ("gl", "vgl"),
            ("_webgl", "vwebgl"),
            ("native_int", "vnative_int"),
            ("glow", "glow"),
            ("größe", "gr_e"),
            ("1st", "v1st"),
            ("ü", "v"),
        ] {
            assert_eq!(plain(name), expected);
        }
    }
}
