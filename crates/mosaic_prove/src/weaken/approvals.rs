//! What a person has accepted, as tables of `mosaic.lock`.
//!
//! ```toml
//! [approval.spec."rows.InviteRow"]
//! hash = "5d0c…"
//! by = "Ana Lopez"
//! on = "2026-05-04"
//! ```
//!
//! An approval counts for one component and for one spec, by its hash. When the spec changes again, the comparison starts over.

use std::fmt::Write as _;

use mosaic_ir::Program;

use super::{Weakened, clauses, hash};

/// What the names of the tables start with that this uses.
pub const TABLE: &str = "approval.spec";

/// A spec that a person has accepted although it says less than the one before.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Approval {
    /// The component or kernel.
    pub path: String,
    /// Stands for its spec: see [`Weakened::spec`].
    pub spec: String,
    /// Who has accepted it.
    pub by: String,
    /// On which day, as in `2026-05-04`.
    pub on: String,
}

/// All of them.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Approvals {
    /// In the order of the file.
    pub all: Vec<Approval>,
}

impl Approvals {
    /// Reads the tables called [`TABLE`] from the text of `mosaic.lock`, or of only these. The rest of the file is left alone, and an entry
    /// that isn't complete doesn't count.
    pub fn read(text: &str) -> Self {
        let mut all: Vec<Approval> = Vec::new();
        let mut is_inside = false;
        for line in text.lines().map(str::trim) {
            if let Some(header) = line.strip_prefix('[') {
                let path = header.trim_start().strip_prefix(TABLE);
                let path = path.and_then(|rest| rest.trim_start().strip_prefix('.'));
                is_inside = path.is_some();
                all.extend(path.map(|path| Approval {
                    path: unquoted(path.trim_start()),
                    ..Approval::default()
                }));
            }
            let (true, Some(entry), Some((key, value))) =
                (is_inside, all.last_mut(), line.split_once('='))
            else {
                continue;
            };
            let place = match key.trim() {
                "hash" => &mut entry.spec,
                "by" => &mut entry.by,
                "on" => &mut entry.on,
                _ => continue,
            };
            *place = unquoted(value.trim());
        }
        all.retain(|entry| {
            let parts = [&entry.path, &entry.spec, &entry.by, &entry.on];
            parts.iter().all(|part| !part.is_empty())
        });
        Self { all }
    }

    /// The tables as text, for `mosaic.lock`.
    pub fn write(&self) -> String {
        let mut out = String::new();
        for approval in &self.all {
            if !out.is_empty() {
                out.push('\n');
            }
            let _ = writeln!(out, "[{TABLE}.{}]", quoted(&approval.path));
            for (key, value) in [
                ("hash", &approval.spec),
                ("by", &approval.by),
                ("on", &approval.on),
            ] {
                let _ = writeln!(out, "{key} = {}", quoted(value));
            }
        }
        out
    }

    /// Whether somebody has accepted this.
    pub fn covers(&self, weakened: &Weakened) -> bool {
        let mut all = self.all.iter();
        all.any(|a| a.path == weakened.path.as_str() && a.spec == weakened.spec)
    }

    /// Writes down that somebody accepts this. An older approval for the same component is replaced.
    pub fn accept(&mut self, weakened: &Weakened, by: &str, on: &str) {
        self.all.retain(|a| a.path != weakened.path.as_str());
        self.all.push(Approval {
            path: weakened.path.to_string(),
            spec: weakened.spec.clone(),
            by: by.into(),
            on: on.into(),
        });
        self.all.sort_by(|a, b| a.path.cmp(&b.path));
    }

    /// Leaves out approvals of specs that have changed since. They have no effect any more.
    pub fn forget_old(&mut self, program: &Program) {
        self.all.retain(|approval| {
            let mut comps = program.comps.iter_enumerated();
            match comps.find(|(_, c)| c.path == *approval.path) {
                Some((id, _)) => hash(&clauses(program, id, "new")) == approval.spec,
                None => true,
            }
        });
    }
}

/// A TOML string on one line.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn unquoted(text: &str) -> String {
    let inner = text.strip_prefix('"').unwrap_or(text);
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('u') => {
                    let code: String = chars.by_ref().take(4).collect();
                    let code = u32::from_str_radix(&code, 16).ok();
                    out.extend(code.and_then(char::from_u32));
                }
                Some(c) => out.push(c),
                None => {}
            },
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_survive() {
        let approvals = Approvals {
            all: vec![Approval {
                path: "rows.InviteRow".into(),
                spec: "5d0c".into(),
                by: "Ana \"the \\ reviewer\" Lopez\t".into(),
                on: "2026-05-04".into(),
            }],
        };
        let text = approvals.write();
        assert_eq!(Approvals::read(&text), approvals);
        let file = format!(
            "# Written by a tool\n\n[[package]]\ngit = \"x\"\n\n{text}\n[kernel.blur]\nhash = \"y\"\n"
        );
        assert_eq!(Approvals::read(&file), approvals);
    }

    #[test]
    fn half_an_approval_is_none() {
        let text = "[approval.spec.\"rows.InviteRow\"]\nhash = \"5d0c\"\n";
        assert_eq!(Approvals::read(text), Approvals::default());
    }
}
