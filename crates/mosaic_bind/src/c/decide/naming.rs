//! Names of parameters. Nobody compares them with those in C, so they can be better.

use std::collections::HashMap;

use super::Decide;
use super::handles::Key;
use crate::c::known::Known;
use crate::c::tree::Kind;
use crate::model::{Pass, Type};

/// How a library calls its handles most of the time: `db` for `sqlite3*`.
#[derive(Default)]
pub(super) struct Naming<'h> {
    usual: HashMap<Key<'h>, String>,
}

/// Letters in front of names that say what type something has: `pDb`, `zSql`, `ppStmt`. `n` says more than that.
const POINTERS: &[&str] = &["pp", "pz", "pn", "pi", "pb", "lp", "p", "h"];
const TEXTS: &[&str] = &["lpsz", "lpcsz", "psz", "pcsz", "sz", "lp", "pz", "p", "z"];
const NUMBERS: &[&str] = &["dw", "i", "e", "b", "f", "u"];
const FUNCTIONS: &[&str] = &["pfn", "lpfn", "p", "x"];

impl<'h> Decide<'h> {
    /// Counts how handles are called.
    pub(super) fn usual_names(&self) -> Naming<'h> {
        let mut counts: HashMap<Key<'h>, Vec<(String, usize)>> = HashMap::new();
        for known in self.known {
            for (param, name) in known.func.sig.params.iter().zip(&known.names) {
                let Some(key) = self.key(&param.ty).filter(|_| !name.is_empty()) else {
                    continue;
                };
                let name = without(name, POINTERS);
                // `lua_State *L` stands for no word, and one other name among fifty isn't the usual one.
                let name = if name.len() == 1 { String::new() } else { name };
                let all = counts.entry(key).or_default();
                match all.iter_mut().find(|(it, _)| *it == name) {
                    Some((_, count)) => *count += 1,
                    None => all.push((name, 1)),
                }
            }
        }
        // The first one, if two are used as often.
        let best = |all: Vec<(String, usize)>| {
            all.into_iter()
                .rev()
                .max_by_key(|(_, count)| *count)
                .map(|(name, _)| name)
        };
        let usual = counts
            .into_iter()
            .filter_map(|(key, all)| Some((key, best(all).filter(|name| !name.is_empty())?)));
        Naming {
            usual: usual.collect(),
        }
    }

    /// The name of a type without that of the library: `Stmt` for `Sqlite3Stmt`.
    pub(super) fn short(&self, name: &str) -> String {
        let module = crate::names::module(self.header);
        let mut rest = [&module, &self.prefix].into_iter().filter_map(|prefix| {
            let rest = name.strip_prefix(&crate::names::upper_camel(prefix))?;
            rest.starts_with(char::is_uppercase).then_some(rest)
        });
        rest.next().unwrap_or(name).to_owned()
    }

    /// The name of a parameter that has become `ty`, before it is changed to snake case. Empty if nothing says one.
    pub(super) fn param_name(&self, known: &Known<'h>, i: usize, ty: &Type, pass: Pass) -> String {
        let (name, given) = (&known.names[i], &known.func.sig.params[i].ty);
        let of = match ty {
            Type::Optional(of) => of,
            ty => ty,
        };
        let handle = match of {
            Type::Named(name) if !name.is_empty() => Some(self.short(name)),
            _ => None,
        };
        // In `lua_closethread(L, from)`, `L` is the usual one.
        let is_like = |(param, name): &(&crate::c::tree::Param<'h>, &String)| {
            name.len() < 2 && self.tree.is_same(given, &param.ty)
        };
        let all = known.func.sig.params.iter().zip(&known.names);
        let is_alone = all.filter(is_like).count() == 1;
        if name.len() == 1
            && is_alone
            && let Some(handle) = &handle
        {
            let usual = self.key(given).and_then(|key| self.naming.usual.get(&key));
            return usual.unwrap_or(handle).clone();
        }
        if !name.is_empty() {
            let is_function = matches!(
                self.tree.inner(given).map(|of| self.tree.bare(of).kind),
                Some(Kind::Func(_))
            );
            return without(
                name,
                match of {
                    _ if is_function => FUNCTIONS,
                    _ if pass == Pass::Out => POINTERS,
                    Type::Named(_) | Type::List(_) => POINTERS,
                    Type::String | Type::Bytes => TEXTS,
                    Type::Int(_) | Type::Bool | Type::Float | Type::Float32 => NUMBERS,
                    _ => &[],
                },
            );
        }
        let key = self
            .key(given)
            .or_else(|| self.key(self.tree.inner(given)?));
        if let Some(usual) = key.and_then(|key| self.naming.usual.get(&key)) {
            return usual.clone();
        }
        if let Some(noun) = known.noun(i) {
            return noun;
        }
        match of {
            Type::Named(_) => handle.unwrap_or_default(),
            Type::String => "text".to_owned(),
            // `curl_easy_strerror(CURLcode)`
            Type::Int(_) => match given.kind {
                Kind::Named(name) => {
                    let name = name.to_lowercase();
                    let all = [
                        "code", "error", "status", "option", "mode", "type", "kind", "format",
                        "flags",
                    ];
                    all.into_iter()
                        .find(|word| name.ends_with(word))
                        .unwrap_or("")
                        .to_owned()
                }
                _ => String::new(),
            },
            Type::Bytes | Type::List(_) => "data".to_owned(),
            _ => String::new(),
        }
    }
}

/// A name without the letters in front that say its type.
fn without(name: &str, prefixes: &[&str]) -> String {
    for prefix in prefixes {
        let Some(rest) = name.strip_prefix(prefix) else {
            continue;
        };
        let mut chars = rest.chars();
        // `pDb`, but not `pixels` and `iD`.
        let is_word = chars.next().is_some_and(char::is_uppercase)
            && (chars
                .next()
                .is_some_and(|c| c.is_lowercase() || c.is_ascii_digit())
                || rest.len() > 1 && !rest.contains(char::is_lowercase));
        if is_word {
            return rest.to_owned();
        }
    }
    name.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_in_front() {
        for (name, prefixes, wanted) in [
            ("ppDb", POINTERS, "Db"),
            ("pStmt", POINTERS, "Stmt"),
            ("pixels", POINTERS, "pixels"),
            ("p", POINTERS, "p"),
            ("pX", POINTERS, "pX"),
            ("zSql", TEXTS, "Sql"),
            ("lpszName", TEXTS, "Name"),
            ("size", TEXTS, "size"),
            ("iCol", NUMBERS, "Col"),
            ("nByte", NUMBERS, "nByte"),
            ("zSQL", TEXTS, "SQL"),
            ("pIDs", POINTERS, "pIDs"),
            ("xDel", FUNCTIONS, "Del"),
        ] {
            assert_eq!(without(name, prefixes), wanted, "{name}");
        }
    }
}
