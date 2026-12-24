//! Statements in a normal form, and the rules that say when one is at least as strong as another.
//!
//! The rules are those of the language's specification (chapter 16, Weakening). They look at the form of statements and not at what the program
//! does, so the answer is the same everywhere, and a change of the program can't make a weaker spec look as strong as before.

use std::fmt;

use mosaic_solver::Rational;

/// A statement in normal form.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Norm {
    /// `true` or `false`.
    Truth(bool),
    /// All of them, in a fixed order.
    All(Vec<Self>),
    /// At least one of them, in a fixed order.
    Any(Vec<Self>),
    /// `forall #n in domain: body`, or `exists`. `where` is a part of the body.
    Each {
        /// `exists`
        exists: bool,
        /// What it goes through.
        domain: String,
        /// What it says about each.
        body: Box<Self>,
    },
    /// A comparison of numbers.
    Most(Most),
    /// Another condition.
    Fact(String),
    /// The opposite of a [`Norm::Most`] or a [`Norm::Fact`].
    Not(Box<Self>),
}

/// `left <= right + limit`, or `<`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Most {
    /// A sum without a constant.
    pub left: String,
    /// Another one.
    pub right: String,
    /// The constant.
    pub limit: Rational,
    /// `<`
    pub strict: bool,
}

impl Norm {
    /// All of these.
    pub fn all(parts: impl IntoIterator<Item = Self>) -> Self {
        Self::join(parts, true)
    }

    /// Any of these.
    pub fn any(parts: impl IntoIterator<Item = Self>) -> Self {
        Self::join(parts, false)
    }

    fn join(parts: impl IntoIterator<Item = Self>, all: bool) -> Self {
        let mut flat = Vec::new();
        for part in parts {
            match part {
                Self::Truth(value) if value == all => {}
                Self::Truth(value) => return Self::Truth(value),
                Self::All(inner) if all => flat.extend(inner),
                Self::Any(inner) if !all => flat.extend(inner),
                other => flat.push(other),
            }
        }
        flat.sort();
        flat.dedup();
        match flat.len() {
            0 => Self::Truth(all),
            1 => flat.remove(0),
            _ if all => Self::All(flat),
            _ => Self::Any(flat),
        }
    }

    /// The opposite, with `!` as far inside as it goes. It stays in front of comparisons, since neither of two numbers is the lower one if one
    /// of them is NaN.
    #[must_use]
    pub fn negated(self) -> Self {
        match self {
            Self::Truth(value) => Self::Truth(!value),
            Self::All(parts) => Self::any(parts.into_iter().map(Self::negated)),
            Self::Any(parts) => Self::all(parts.into_iter().map(Self::negated)),
            Self::Each {
                exists,
                domain,
                body,
            } => Self::Each {
                exists: !exists,
                domain,
                body: Box::new(body.negated()),
            },
            Self::Not(inner) => *inner,
            other => Self::Not(Box::new(other)),
        }
    }

    /// Whether the rules say that this is at least as strong as another statement: whenever it holds, so does the other. `false` can also
    /// mean that no rule is about it.
    pub fn implies(&self, other: &Self) -> bool {
        if self == other {
            return true;
        }
        match (self, other) {
            (Self::Truth(false), _) | (_, Self::Truth(true)) => true,
            (_, Self::All(parts)) => parts.iter().all(|part| self.implies(part)),
            (Self::Any(parts), _) => parts.iter().all(|part| part.implies(other)),
            (Self::All(parts), Self::Any(any)) => {
                parts.iter().any(|part| part.implies(other))
                    || any.iter().any(|part| self.implies(part))
            }
            (Self::All(parts), _) => parts.iter().any(|part| part.implies(other)),
            (_, Self::Any(parts)) => parts.iter().any(|part| self.implies(part)),
            (
                Self::Each {
                    exists,
                    domain,
                    body,
                },
                Self::Each {
                    exists: other_exists,
                    domain: other_domain,
                    body: other_body,
                },
            ) => exists == other_exists && domain == other_domain && body.implies(other_body),
            (Self::Most(a), Self::Most(b)) => a.implies(b),
            (Self::Not(a), Self::Not(b)) => b.implies(a),
            _ => false,
        }
    }
}

impl Most {
    fn implies(&self, other: &Self) -> bool {
        self.left == other.left
            && self.right == other.right
            && match (self.strict, other.strict) {
                (false, true) => self.limit < other.limit,
                _ => self.limit <= other.limit,
            }
    }
}

impl fmt::Display for Norm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |f: &mut fmt::Formatter<'_>, parts: &[Self], between: &str| {
            for (i, part) in parts.iter().enumerate() {
                if i > 0 {
                    f.write_str(between)?;
                }
                write!(f, "({part})")?;
            }
            Ok(())
        };
        match self {
            Self::Truth(value) => write!(f, "{value}"),
            Self::All(parts) => list(f, parts, " && "),
            Self::Any(parts) => list(f, parts, " || "),
            Self::Each {
                exists,
                domain,
                body,
            } => {
                let word = if *exists { "exists" } else { "forall" };
                write!(f, "{word} {domain} {{ {body} }}")
            }
            Self::Most(m) => {
                let op = if m.strict { "<" } else { "<=" };
                write!(f, "{} {op} {} + {}", m.left, m.right, m.limit)
            }
            Self::Fact(fact) => f.write_str(fact),
            Self::Not(inner) => write!(f, "!({inner})"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(name: &str) -> Norm {
        Norm::Fact(name.into())
    }

    fn most(limit: i64, strict: bool) -> Norm {
        Norm::Most(Most {
            left: "a".into(),
            right: "b".into(),
            limit: limit.into(),
            strict,
        })
    }

    #[test]
    fn tighter_limits_are_stronger() {
        assert!(most(3, false).implies(&most(4, false)));
        assert!(most(3, true).implies(&most(3, false)));
        assert!(!most(3, false).implies(&most(3, true)));
        assert!(most(2, false).implies(&most(3, true)));
        assert!(!most(4, false).implies(&most(3, false)));
        assert!(most(4, false).negated().implies(&most(3, false).negated()));
        assert!(!most(3, false).negated().implies(&most(4, false).negated()));
    }

    #[test]
    fn parts_count() {
        let (a, b, c) = (fact("a"), fact("b"), fact("c"));
        let both = Norm::all([b.clone(), a.clone()]);
        assert_eq!(both, Norm::all([a.clone(), b.clone(), a.clone()]));
        assert!(both.implies(&a) && !a.implies(&both));
        let either = Norm::any([a.clone(), b.clone()]);
        assert!(a.implies(&either) && !either.implies(&a));
        assert!(both.implies(&either));
        assert!(Norm::any([a.clone(), b.clone()]).implies(&Norm::any([c.clone(), b, a.clone()])));
        assert!(Norm::Truth(false).implies(&c) && a.implies(&Norm::Truth(true)));
    }

    #[test]
    fn a_condition_on_what_is_looked_at_says_less() {
        let each = |body| Norm::Each {
            exists: false,
            domain: "self.texts".into(),
            body: Box::new(body),
        };
        let all = each(fact("tall"));
        let some = each(Norm::any([fact("visible").negated(), fact("tall")]));
        assert!(all.implies(&some));
        assert!(!some.implies(&all));
        assert!(some.negated().implies(&all.negated()));
    }
}
