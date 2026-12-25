//! What is different between two values of the same type.

use mosaic_ir::{Program, Ty, TyId};

use super::{List, Map, Set, Value, identical, show};

/// Items that are compared one with each other, at most. Longer lists that are different everywhere count as changed altogether.
const MOST: usize = 200;

/// New or lost items next to each other whose values are told. Of the others, only the number is.
const TOLD: usize = 3;

/// One difference between two values, as small as possible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Differs {
    /// Where it is, as a program would write it: `.name`, `[2].done`. Empty for all of the value.
    pub at: String,
    /// What it is.
    pub kind: Difference,
}

/// See [`Differs`]. Values are as they would be written in the program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Difference {
    /// It has another value.
    Other {
        /// The one before.
        from: String,
        /// The one now.
        to: String,
    },
    /// Items that weren't there before, next to each other. `at` is the first one.
    New {
        /// The first few of them.
        items: Vec<String>,
        /// How many there are.
        count: usize,
    },
    /// Items that are gone, next to each other. `at` is where the first one was.
    Gone {
        /// The first few of them.
        items: Vec<String>,
        /// How many there are.
        count: usize,
    },
}

/// Everything that is different between two values, in the order in which it is written. Nothing if they are the same.
pub fn differs(program: &Program, ty: TyId, a: &Value, b: &Value) -> Vec<Differs> {
    let mut cx = Compare {
        program,
        found: Vec::new(),
        at: String::new(),
    };
    cx.any(ty, a, b);
    cx.found
}

struct Compare<'a> {
    program: &'a Program,
    found: Vec<Differs>,
    /// Where it is now.
    at: String,
}

impl Compare<'_> {
    fn add(&mut self, kind: Difference) {
        self.found.push(Differs {
            at: self.at.clone(),
            kind,
        });
    }

    fn whole(&mut self, ty: TyId, a: &Value, b: &Value) {
        self.add(Difference::Other {
            from: show(self.program, ty, a),
            to: show(self.program, ty, b),
        });
    }

    fn inside(&mut self, step: &str, ty: TyId, a: &Value, b: &Value) {
        let length = self.at.len();
        self.at.push_str(step);
        self.any(ty, a, b);
        self.at.truncate(length);
    }

    fn any(&mut self, ty: TyId, a: &Value, b: &Value) {
        if identical(a, b) {
            return;
        }
        match (self.program.types.get(ty), a, b) {
            (Ty::Refined(id), ..) => self.any(self.program.refined[*id].base, a, b),
            (Ty::Optional(inner), ..) => match (a.clone().into_option(), b.clone().into_option()) {
                (Some(a), Some(b)) => self.any(*inner, &a, &b),
                _ => self.whole(ty, a, b),
            },
            (Ty::Struct(id, _), Value::Struct(x), Value::Struct(y)) => {
                let program = self.program;
                let fields = program.structs[*id].fields.iter();
                let parts: Vec<_> = fields
                    .zip(x.as_slice().iter().zip(y.as_slice()))
                    .filter(|(_, (x, y))| !identical(x, y))
                    .collect();
                // Something else altogether, like the next page of a book.
                if parts.len() > 1 && parts.len() == x.as_slice().len() {
                    return self.whole(ty, a, b);
                }
                for (field, (x, y)) in parts {
                    self.inside(&format!(".{}", field.name), field.ty, x, y);
                }
            }
            (Ty::Enum(id, _), Value::Enum(x, more_x), Value::Enum(y, more_y)) if x == y => {
                let program = self.program;
                let Some(case) = program.enums[*id].cases.get(*x as usize) else {
                    return;
                };
                let parts = case.payload.iter();
                let parts = parts.zip(more_x.as_slice().iter().zip(more_y.as_slice()));
                for ((name, ty), (x, y)) in parts {
                    let step = match name.filter(|_| case.payload.len() > 1) {
                        Some(name) => format!(".{}.{name}", case.name),
                        None => format!(".{}", case.name),
                    };
                    self.inside(&step, *ty, x, y);
                }
            }
            (Ty::List(item), Value::List(x), Value::List(y)) if x.as_bytes().is_none() => {
                self.lists(ty, *item, x, y);
            }
            (Ty::Map(key, item), Value::Map(x), Value::Map(y)) => self.maps(*key, *item, x, y),
            (Ty::Set(item), Value::Set(x), Value::Set(y)) => self.sets(*item, x, y),
            _ => self.whole(ty, a, b),
        }
    }

    fn lists(&mut self, ty: TyId, item: TyId, a: &List, b: &List) {
        let (x, y): (Vec<Value>, Vec<Value>) = (a.iter().collect(), b.iter().collect());
        let same = |(a, b): &(&Value, &Value)| identical(a, b);
        let start = x.iter().zip(&y).take_while(same).count();
        let ends = x[start..].iter().rev().zip(y[start..].iter().rev());
        let end = ends.take_while(same).count();
        let (from, to) = (&x[start..x.len() - end], &y[start..y.len() - end]);
        if from.is_empty() || to.is_empty() {
            self.items(item, start, from, to);
            return;
        }
        if from.len() == to.len() {
            let is_moved = |a: &Value| to.iter().any(|b| identical(a, b));
            if from.len() <= MOST && from.iter().all(is_moved) {
                // The same items in another order.
                let show = |list: &[Value]| {
                    let items = list.iter().map(|value| show(self.program, item, value));
                    format!("[{}]", items.collect::<Vec<_>>().join(", "))
                };
                let (from, to) = (show(from), show(to));
                return self.add(Difference::Other { from, to });
            }
            for (at, (a, b)) in from.iter().zip(to).enumerate() {
                self.inside(&format!("[{}]", start + at), item, a, b);
            }
            return;
        }
        if from.len() > MOST || to.len() > MOST {
            return self.whole(ty, &Value::List(a.clone()), &Value::List(b.clone()));
        }
        // Items that are in both, in the same order. What is between them is new or gone.
        let mut both = vec![vec![0u32; to.len() + 1]; from.len() + 1];
        for i in (0..from.len()).rev() {
            for j in (0..to.len()).rev() {
                both[i][j] = match identical(&from[i], &to[j]) {
                    true => both[i + 1][j + 1] + 1,
                    false => both[i + 1][j].max(both[i][j + 1]),
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < from.len() || j < to.len() {
            let (i0, j0) = (i, j);
            while (i < from.len() || j < to.len())
                && !(i < from.len() && j < to.len() && identical(&from[i], &to[j]))
            {
                match j == to.len() || i < from.len() && both[i + 1][j] >= both[i][j + 1] {
                    true => i += 1,
                    false => j += 1,
                }
            }
            if i - i0 == j - j0 {
                for (a, b, at) in (0..i - i0).map(|k| (&from[i0 + k], &to[j0 + k], j0 + k)) {
                    self.inside(&format!("[{}]", start + at), item, a, b);
                }
            } else {
                self.items(item, start + i0, &from[i0..i], &[]);
                self.items(item, start + j0, &[], &to[j0..j]);
            }
            (i, j) = (i + 1, j + 1);
        }
    }

    /// Items that are gone, or new ones.
    fn items(&mut self, ty: TyId, at: usize, gone: &[Value], new: &[Value]) {
        let told = |items: &[Value]| {
            let items = items.iter().take(TOLD);
            items.map(|value| show(self.program, ty, value)).collect()
        };
        let kinds = [
            (
                gone.len(),
                Difference::Gone {
                    items: told(gone),
                    count: gone.len(),
                },
            ),
            (
                new.len(),
                Difference::New {
                    items: told(new),
                    count: new.len(),
                },
            ),
        ];
        let length = self.at.len();
        self.at.push_str(&format!("[{at}]"));
        for (_, kind) in kinds.into_iter().filter(|(count, _)| *count > 0) {
            self.add(kind);
        }
        self.at.truncate(length);
    }

    fn maps(&mut self, key: TyId, item: TyId, a: &Map, b: &Map) {
        let entries = a.iter().map(|(name, _)| name);
        let new = b
            .iter()
            .map(|(name, _)| name)
            .filter(|name| a.get(name).is_none());
        for name in entries.chain(new) {
            let step = format!("[{}]", show(self.program, key, name));
            match (a.get(name), b.get(name)) {
                (Some(x), Some(y)) => self.inside(&step, item, x, y),
                (x, y) => {
                    let length = self.at.len();
                    self.at.push_str(&step);
                    let told = |value: &Value| vec![show(self.program, item, value)];
                    let kind = match (x, y) {
                        (Some(x), _) => Difference::Gone {
                            items: told(x),
                            count: 1,
                        },
                        (_, Some(y)) => Difference::New {
                            items: told(y),
                            count: 1,
                        },
                        _ => unreachable!("the name is from one of them"),
                    };
                    self.add(kind);
                    self.at.truncate(length);
                }
            }
        }
    }

    fn sets(&mut self, item: TyId, a: &Set, b: &Set) {
        let only = |a: &Set, b: &Set| {
            let mut count = 0;
            let mut items = Vec::new();
            for value in a.iter().filter(|value| !b.contains(value)) {
                count += 1;
                if items.len() < TOLD {
                    items.push(show(self.program, item, value));
                }
            }
            (items, count)
        };
        let ((gone, lost), (new, more)) = (only(a, b), only(b, a));
        if lost > 0 {
            self.add(Difference::Gone {
                items: gone,
                count: lost,
            });
        }
        if more > 0 {
            self.add(Difference::New {
                items: new,
                count: more,
            });
        }
    }
}
