//! What is said about the look of a view, and which of several sources wins.

use mosaic_abi::{InputKind, PropId};
use mosaic_base::IndexVec;
use mosaic_ir::visit::VisitorMut;
use mosaic_ir::{
    Arm, Attr, Code, Const, Expr, ExprKind, Local, LocalId, Pattern, Rule, StyleCond, Ty, TypeTable,
};

/// Values for the properties of one node: some that always hold, and rules, of which later ones win.
///
/// A sheet comes from one source or from several that were put together with [`Sheet::over`]. No property has a value or
/// rule that a stronger source hides anyway.
#[derive(Clone, Default, Debug)]
pub(crate) struct Sheet {
    pub attrs: Vec<Attr>,
    pub rules: Vec<Rule>,
}

/// What a list of arguments, a template or a theme says about a call of a component.
///
/// This is where templates come in: each becomes a [`Styling`], and [`Styling::over`] puts them together, from the
/// weakest to the strongest. [`super::Body::use_component`] does so with what [`super::Body::templates`] gives.
#[derive(Clone, Default, Debug)]
pub(crate) struct Styling {
    /// For the node at the root.
    pub sheet: Sheet,
    /// For properties that the component has itself. Later ones win.
    pub own: Vec<Own>,
}

/// A value for a property of the component itself.
#[derive(Clone, Debug)]
pub(crate) struct Own {
    /// Which property.
    pub prop: usize,
    /// It only counts while this holds.
    pub cond: Option<StyleCond>,
    pub value: Code,
}

impl Styling {
    /// Puts a stronger source on top.
    pub fn over(&mut self, stronger: Self, types: &TypeTable) {
        self.sheet.over(stronger.sheet, types);
        self.own.extend(stronger.own);
    }

    /// Makes everything depend on a condition.
    pub fn when(self, cond: &StyleCond) -> Self {
        let own = self.own.into_iter().map(|own| Own {
            cond: Some(match own.cond {
                Some(inner) => both(cond.clone(), inner),
                None => cond.clone(),
            }),
            ..own
        });
        Self {
            sheet: self.sheet.when(cond),
            own: own.collect(),
        }
    }
}

impl Sheet {
    /// Puts a stronger source on top. Where its value is `none`, what was there before still counts.
    pub fn over(&mut self, stronger: Self, types: &TypeTable) {
        let mut leaving = Vec::new();
        for attr in stronger.attrs {
            let can_be_none = matches!(types.get(attr.value.expr.ty), Ty::Optional(_));
            if can_be_none && self.has(attr.prop) {
                leaving.push(attr);
            } else {
                self.drop(attr.prop);
                self.attrs.push(attr);
            }
        }
        if !leaving.is_empty() {
            self.rules.push(Rule {
                cond: StyleCond::All(Vec::new()),
                attrs: leaving,
            });
        }
        for rule in stronger.rules {
            self.hide(&rule, types);
            self.rules.push(rule);
        }
    }

    /// Leaves out what rules say that never counts because another one comes after them.
    fn hide(&mut self, by: &Rule, types: &TypeTable) {
        let can_be_none = |a: &&Attr| matches!(types.get(a.value.expr.ty), Ty::Optional(_));
        let wins = by.attrs.iter().filter(|a| !can_be_none(a));
        let wins: Vec<PropId> = wins.map(|a| a.prop).collect();
        if !parts(&by.cond).iter().all(is_plain) {
            return;
        }
        for rule in &mut self.rules {
            let own = parts(&rule.cond);
            let mut asked = parts(&by.cond).iter();
            if asked.all(|part| own.iter().any(|own| is_same(own, part))) {
                rule.attrs.retain(|a| !wins.contains(&a.prop));
            }
        }
        self.rules.retain(|r| !r.attrs.is_empty());
    }

    /// Lets a field for passwords hide them. This is weaker than everything that is said about `secure` itself.
    pub fn hide_passwords(&mut self, types: &TypeTable) {
        let kind = |attr: &&Attr| attr.prop == PropId::Input;
        let in_rules = self.rules.iter().flat_map(|rule| &rule.attrs);
        let mut kinds = self.attrs.iter().chain(in_rules).filter(kind);
        if !kinds.any(|attr| can_be_password(&attr.value.expr)) {
            return;
        }
        let secure = |attrs: &[Attr]| -> Vec<Attr> {
            let secure = attrs.iter().filter(kind).map(|attr| Attr {
                prop: PropId::Secure,
                value: is_password(&attr.value),
            });
            secure.collect()
        };
        let rules = self.rules.iter().map(|rule| Rule {
            cond: rule.cond.clone(),
            attrs: secure(&rule.attrs),
        });
        let mut hidden = Self {
            attrs: secure(&self.attrs),
            rules: rules.filter(|rule| !rule.attrs.is_empty()).collect(),
        };
        hidden.over(std::mem::take(self), types);
        *self = hidden;
    }

    /// Makes everything depend on a condition.
    pub fn when(self, cond: &StyleCond) -> Self {
        let mut rules = Vec::with_capacity(self.rules.len() + 1);
        if !self.attrs.is_empty() {
            rules.push(Rule {
                cond: cond.clone(),
                attrs: self.attrs,
            });
        }
        rules.extend(self.rules.into_iter().map(|rule| Rule {
            cond: both(cond.clone(), rule.cond),
            attrs: rule.attrs,
        }));
        Self {
            attrs: Vec::new(),
            rules,
        }
    }

    /// Everything that it says, under any condition.
    pub fn all(&self) -> impl Iterator<Item = &Attr> {
        let rules = self.rules.iter().flat_map(|r| &r.attrs);
        self.attrs.iter().chain(rules)
    }

    fn has(&self, prop: PropId) -> bool {
        self.all().any(|a| a.prop == prop)
    }

    fn drop(&mut self, prop: PropId) {
        self.attrs.retain(|a| a.prop != prop);
        for rule in &mut self.rules {
            rule.attrs.retain(|a| a.prop != prop);
        }
        self.rules.retain(|r| !r.attrs.is_empty());
    }
}

/// The kinds of text that a field hides.
const PASSWORDS: [u32; 2] = [InputKind::Password as u32, InputKind::NewPassword as u32];

/// Whether an [`InputKind`] can be one of [`PASSWORDS`], as far as it is written there.
fn can_be_password(input: &Expr) -> bool {
    match &input.kind {
        ExprKind::Variant(case, _) => PASSWORDS.contains(case),
        ExprKind::Block(_, Some(last)) => can_be_password(last),
        ExprKind::If(_, then, Some(or_else)) => can_be_password(then) || can_be_password(or_else),
        ExprKind::Match(_, arms) => arms.iter().any(|arm| can_be_password(&arm.body)),
        _ => true,
    }
}

/// Whether an [`InputKind`] is one of [`PASSWORDS`].
fn is_password(input: &Code) -> Code {
    let span = input.expr.span;
    let fixed = |is| Expr::new(ExprKind::Const(Const::Bool(is)), TypeTable::BOOL, span);
    let arm = |pattern, is| Arm {
        pattern,
        guard: None,
        body: fixed(is),
    };
    let expr = if let ExprKind::Variant(case, _) = &input.expr.kind {
        fixed(PASSWORDS.contains(case))
    } else {
        let either = PASSWORDS.map(|case| Pattern::Variant(case, Vec::new()));
        let arms = vec![
            arm(Pattern::Or(either.into()), true),
            arm(Pattern::Any, false),
        ];
        let kind = ExprKind::Match(Box::new(input.expr.clone()), arms);
        Expr::new(kind, TypeTable::BOOL, span)
    };
    Code {
        expr,
        ..input.clone()
    }
}

/// Both conditions hold.
fn both(a: StyleCond, b: StyleCond) -> StyleCond {
    let mut all = Vec::new();
    for cond in [a, b] {
        let more = match cond {
            StyleCond::All(inner) => inner,
            other => vec![other],
        };
        for cond in more {
            if !all.iter().any(|known| is_same(known, &cond)) {
                all.push(cond);
            }
        }
    }
    match all.len() {
        1 => all.swap_remove(0),
        _ => StyleCond::All(all),
    }
}

/// What has to hold for a condition.
fn parts(cond: &StyleCond) -> &[StyleCond] {
    match cond {
        StyleCond::All(parts) => parts,
        one => std::slice::from_ref(one),
    }
}

/// Whether [`is_same`] can compare it.
fn is_plain(cond: &StyleCond) -> bool {
    is_same(cond, cond)
}

/// Whether two conditions are surely the same. Those with code never are.
fn is_same(a: &StyleCond, b: &StyleCond) -> bool {
    match (a, b) {
        (StyleCond::Interaction(a), StyleCond::Interaction(b)) => a == b,
        (StyleCond::Dark, StyleCond::Dark)
        | (StyleCond::ReducedMotion, StyleCond::ReducedMotion)
        | (StyleCond::CanHover, StyleCond::CanHover) => true,
        (StyleCond::SelfWidth(from, below), StyleCond::SelfWidth(a, b))
        | (StyleCond::WindowWidth(from, below), StyleCond::WindowWidth(a, b)) => {
            (from, below) == (a, b)
        }
        (StyleCond::Not(a), StyleCond::Not(b)) => is_same(a, b),
        _ => false,
    }
}

// Locals

/// Gives an expression the locals that it uses, and no others.
pub(in crate::body) fn alone(locals: &IndexVec<LocalId, Local>, expr: Expr) -> Code {
    let mut own = IndexVec::new();
    let expr = moved(locals, expr, &mut own);
    Code {
        locals: own,
        expr,
        deps: Default::default(),
        needs_size: false,
    }
}

/// Moves an expression to other code: `into` gets the locals that it uses.
pub(in crate::body) fn moved(
    from: &IndexVec<LocalId, Local>,
    mut expr: Expr,
    into: &mut IndexVec<LocalId, Local>,
) -> Expr {
    let mut mover = Mover {
        from,
        new: vec![None; from.len()],
        into,
    };
    mover.expr(&mut expr);
    expr
}

struct Mover<'m> {
    from: &'m IndexVec<LocalId, Local>,
    new: Vec<Option<LocalId>>,
    into: &'m mut IndexVec<LocalId, Local>,
}

impl VisitorMut for Mover<'_> {
    fn local(&mut self, id: &mut LocalId) {
        let new = &mut self.new[id.0 as usize];
        *id = *new.get_or_insert_with(|| self.into.push(self.from[*id].clone()));
    }
}

/// The part of a struct at a place. If the code shows how the struct is made, the other parts are left out.
pub(super) fn part(value: &Expr, index: usize, ty: mosaic_ir::TyId) -> Expr {
    let inner = |e: &Expr| Box::new(part(e, index, ty));
    let kind = match &value.kind {
        // There are fewer after a mistake in the struct of the library.
        ExprKind::Struct(parts) => match parts.get(index) {
            Some(part) => return part.clone(),
            None => ExprKind::Error,
        },
        ExprKind::Block(stmts, Some(last)) => ExprKind::Block(stmts.clone(), Some(inner(last))),
        ExprKind::If(cond, then, Some(or_else))
            if then.ty == value.ty && or_else.ty == value.ty =>
        {
            ExprKind::If(cond.clone(), inner(then), Some(inner(or_else)))
        }
        ExprKind::Match(of, arms) if arms.iter().all(|a| a.body.ty == value.ty) => {
            let arms = arms.iter().map(|arm| Arm {
                body: part(&arm.body, index, ty),
                ..arm.clone()
            });
            ExprKind::Match(of.clone(), arms.collect())
        }
        _ => ExprKind::Field(Box::new(value.clone()), index as u32),
    };
    Expr::new(kind, ty, value.span)
}
