//! Writing C functions around the codes of a component.

use mosaic_ir::{Code, CompId, Expr, TyId};

use super::Views;
use super::site::Site;
use crate::code::args::Want;
use crate::code::function;
use crate::code::value::{Fx, Val};
use crate::code::{Fun, Problem};
use crate::host::Host;
use crate::items::{Item, Needs};

/// A value that was translated: C text, and what evaluating it does. `None` for code that never gives one.
#[derive(Clone, Debug)]
pub(crate) struct Value {
    pub text: String,
    pub fx: Fx,
    pub ty: TyId,
}

/// The body of a function while it is written.
pub(crate) struct Text<'v, 'c, 'p> {
    pub views: &'v Views<'c, 'p>,
    pub out: String,
    pub needs: Needs,
    pub problems: Vec<Problem>,
    pub indent: usize,
    temps: usize,
}

impl<'v, 'c, 'p> Text<'v, 'c, 'p> {
    pub fn new(views: &'v Views<'c, 'p>) -> Self {
        Self {
            views,
            out: String::new(),
            needs: Needs::default(),
            problems: Vec::new(),
            indent: 1,
            temps: 0,
        }
    }

    pub fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    /// Leaves out the variable `f` when nothing uses it.
    pub fn without_unused_frame(&mut self) {
        let Some(at) = self.out.find("  mos_frame *f = ") else {
            return;
        };
        let end = self.out[at..]
            .find('\n')
            .map_or(self.out.len(), |n| at + n + 1);
        if !function::mentions(&self.out[end..], "f") {
            self.out.replace_range(at..end, "");
        }
    }

    /// Runs `write`, and gives what it wrote instead of keeping it. It is `deeper` by so many levels.
    pub fn aside(&mut self, deeper: usize, write: impl FnOnce(&mut Self)) -> String {
        let out = std::mem::take(&mut self.out);
        self.indent += deeper;
        write(self);
        self.indent -= deeper;
        std::mem::replace(&mut self.out, out)
    }

    /// `head { … }`, or on one line when there is only one statement. Nothing when there is none.
    pub fn braces(&mut self, head: &str, body: &str) {
        if body.is_empty() {
            return;
        }
        let line = body.trim();
        let is_simple = !line.contains('\n')
            && ![
                "if ", "for ", "while ", "switch ", "case ", "else", "MOS_", "{", "\u{1}",
            ]
            .iter()
            .any(|start| line.starts_with(start))
            && !line.contains('\u{2}')
            && line.ends_with(';');
        if is_simple && !head.is_empty() && head.len() + line.len() + 2 * self.indent < 140 {
            self.line(&format!("{head} {line}"));
            return;
        }
        self.line(format!("{head} {{").trim_start());
        self.out.push_str(body);
        self.line("}");
    }

    /// A new name for something in this function.
    pub fn name(&mut self, of: &str) -> String {
        self.temps += 1;
        if self.temps == 1 {
            format!("{of}_")
        } else {
            format!("{of}_{}", self.temps)
        }
    }

    pub fn need(&mut self, item: Item) {
        self.needs.add(item);
    }

    /// `T `, with a space unless it is a pointer.
    pub fn ty(&mut self, ty: TyId) -> String {
        let name = self.views.cx.ty(&mut self.needs, ty).to_owned();
        if name.ends_with('*') {
            name
        } else {
            name + " "
        }
    }

    /// Runs code, with statements that `write` makes of its values. They stand in braces when there are variables in them.
    pub fn code(
        &mut self,
        site: &Site<'v, 'c, 'p>,
        code: &'p Code,
        write: &mut dyn FnMut(&mut Fun<'_, 'p>),
    ) {
        self.code_in(site, Some(site.plan.id), code, write);
    }

    /// The same for code that `host` knows, of this component if it is from one.
    pub fn code_in(
        &mut self,
        host: &dyn Host,
        comp: Option<CompId>,
        code: &'p Code,
        write: &mut dyn FnMut(&mut Fun<'_, 'p>),
    ) {
        let piece = function::piece(self.views.cx, host, comp, code, self.indent, write);
        self.needs.extend(&piece.needs);
        self.problems.extend(piece.problems);
        let text = piece.aside.text;
        if !piece.aside.declares {
            self.out.push_str(&text);
            return;
        }
        self.line("{");
        for line in text.split_inclusive('\n') {
            if !line.starts_with(['\u{1}', '#']) {
                self.out.push_str("  ");
            }
            self.out.push_str(line);
        }
        self.line("}");
    }

    /// The value of a code, for somebody who takes it over. When it needs statements, they are written, and the value is in a new variable called something like `name`.
    pub fn value(&mut self, site: &Site<'v, 'c, 'p>, code: &'p Code, name: &str) -> Value {
        self.value_of(site, code, &code.expr, name)
    }

    /// The same for a part of a code.
    pub fn value_of(
        &mut self,
        site: &Site<'v, 'c, 'p>,
        code: &'p Code,
        expr: &'p Expr,
        name: &str,
    ) -> Value {
        self.value_in(site, Some(site.plan.id), code, expr, name)
    }

    /// The same for code that `host` knows.
    pub fn value_in(
        &mut self,
        host: &dyn Host,
        comp: Option<CompId>,
        code: &'p Code,
        expr: &'p Expr,
        name: &str,
    ) -> Value {
        let ty = expr.ty;
        let mut given: Option<Val> = None;
        let piece = function::piece(self.views.cx, host, comp, code, self.indent, &mut |f| {
            given = Some(f.complete(ty, |f| f.wanted(expr, Want::Own)))
        });
        let val = given.unwrap_or_else(|| Val::constant("0", crate::code::value::Own::Plain));
        if piece.aside.is_empty() && !piece.aside.is_dead {
            self.needs.extend(&piece.needs);
            self.problems.extend(piece.problems);
            return Value {
                text: val.text,
                fx: val.fx,
                ty,
            };
        }
        // It gets an owner, because the variables around it are gone behind the braces.
        let name = self.name(name);
        let c_type = self.ty(ty);
        self.line(&format!("{c_type}{name};"));
        let to = name.clone();
        self.code_in(host, comp, code, &mut |f| {
            let val = f.complete(ty, |f| f.wanted(expr, Want::Own));
            f.stmt(&format!("{to} = {}", val.text), val.fx);
        });
        Value {
            text: name,
            fx: Fx::NONE,
            ty,
        }
    }

    /// Writes a line that comes after a value was worked out, and gives what it is called then.
    pub fn after(&mut self, value: Value, line: &str) -> Value {
        let name = self.name("found");
        let c_type = self.ty(value.ty);
        self.line(&format!("{c_type}{name} = {};", value.text));
        self.line(line);
        Value {
            text: name,
            fx: Fx::NONE,
            ty: value.ty,
        }
    }

    /// Several values from the first to the last, each owned by whoever gets it. What they give can stand in one expression.
    pub fn values(&mut self, all: &[(&Site<'v, 'c, 'p>, &'p Code, String)]) -> Vec<Value> {
        let mut vals: Vec<Value> = Vec::new();
        for (site, code, name) in all {
            let mut val = None;
            let before = self.aside(0, |t| val = Some(t.value(site, code, name)));
            let Some(val) = val else { continue };
            let has_statements = !before.is_empty();
            for (i, (_, _, name)) in all.iter().enumerate().take(vals.len()) {
                let earlier = vals[i].fx;
                if (has_statements && earlier != Fx::NONE) || earlier.conflicts(val.fx) {
                    let name = self.name(name);
                    let c_type = self.ty(vals[i].ty);
                    self.line(&format!("{c_type}{name} = {};", vals[i].text));
                    vals[i].text = name;
                    vals[i].fx = Fx::NONE;
                }
            }
            self.out.push_str(&before);
            vals.push(val);
        }
        vals
    }

    /// Marks where the next lines come from.
    pub fn mark(&mut self, span: mosaic_base::Span) {
        let cx = self.views.cx;
        if cx.options.develop
            && let Some((file, line)) = cx.line(span)
        {
            self.out.push_str(&format!("\u{1}{file} {line}\n"));
        }
    }
}

/// The opposite of a condition.
pub(super) fn not(cond: &str) -> String {
    if let "true" | "false" = cond {
        return (cond == "false").to_string();
    }
    let is_simple = !cond.contains(" && ") && !cond.contains(" || ") && !cond.contains(" ? ");
    if is_simple && cond.matches(" == ").count() == 1 && !cond.starts_with('!') {
        // Calls can have a comparison as an argument.
        let (a, b) = cond.split_once(" == ").unwrap_or_default();
        let is_closed = |s: &str| s.matches('(').count() == s.matches(')').count();
        if is_closed(a) && is_closed(b) {
            return format!("{a} != {b}");
        }
    }
    if cond.contains(' ') {
        format!("!({cond})")
    } else {
        format!("!{cond}")
    }
}

#[cfg(test)]
mod tests {
    use super::not;

    #[test]
    fn opposites() {
        for (cond, opposite) in [
            ("a == b", "a != b"),
            ("mos_str_eq(a, b)", "!(mos_str_eq(a, b))"),
            ("mos_eq(a)", "!mos_eq(a)"),
            ("f(a == b)", "!(f(a == b))"),
            ("a == b && c == d", "!(a == b && c == d)"),
            ("!a == b", "!(!a == b)"),
        ] {
            assert_eq!(not(cond), opposite);
        }
    }
}
