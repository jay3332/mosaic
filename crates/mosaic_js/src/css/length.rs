//! Lengths that are calculated, partly now and partly by the browser.

use super::text::{number, percent, px};

/// A length, or a number without a unit, as far as it is known.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Length {
    /// Pixels. For a number without a unit, the number.
    Px(f64),
    /// A part of what percentages mean, 1 for all of it.
    Part(f64),
    /// So many lines of the font, at least 0.
    Lines(f64),
    /// Text that stands for a length, such as `var(--a)`.
    Text(String),
    Sum(Vec<Length>),
    Max(Vec<Length>),
    Min(Vec<Length>),
    /// Times, or with `true` divided by, a number without a unit.
    Times(Box<Length>, Box<Length>, bool),
}

use Length::{Lines, Max, Min, Part, Px, Sum, Text, Times};

impl Length {
    pub const ZERO: Self = Px(0.0);

    pub fn known(&self) -> Option<f64> {
        match self {
            Px(v) => Some(*v),
            _ => None,
        }
    }

    pub fn is_zero(&self) -> bool {
        self.known() == Some(0.0)
    }

    pub fn sum(parts: impl IntoIterator<Item = Self>) -> Self {
        let (mut fixed, mut rest) = (0.0, Vec::new());
        for part in parts {
            match part {
                Px(v) => fixed += v,
                Sum(inner) => {
                    for part in inner {
                        match part {
                            Px(v) => fixed += v,
                            part => rest.push(part),
                        }
                    }
                }
                part => rest.push(part),
            }
        }
        if fixed != 0.0 || rest.is_empty() {
            rest.push(Px(fixed));
        }
        if rest.len() == 1 {
            rest.remove(0)
        } else {
            Sum(rest)
        }
    }

    pub fn max(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut out = Self::limit(parts, f64::max, Max);
        if let Max(parts) = &mut out
            && let Some(Px(least)) = parts.last()
            && parts
                .iter()
                .rev()
                .skip(1)
                .any(|part| part.least() >= Some(*least))
        {
            parts.pop();
            if parts.len() == 1 {
                return parts.remove(0);
            }
        }
        out
    }

    /// A number of pixels that this is never less than, if there is one that can be told.
    fn least(&self) -> Option<f64> {
        match self {
            Px(v) => Some(*v),
            Lines(_) => Some(0.0),
            Sum(parts) => parts.iter().map(Self::least).sum(),
            _ => None,
        }
    }

    pub fn min(parts: impl IntoIterator<Item = Self>) -> Self {
        Self::limit(parts, f64::min, Min)
    }

    fn limit(
        parts: impl IntoIterator<Item = Self>,
        better: fn(f64, f64) -> f64,
        make: fn(Vec<Self>) -> Self,
    ) -> Self {
        let (mut fixed, mut rest) = (None, Vec::new());
        for part in parts {
            match part {
                Px(v) => fixed = Some(fixed.map_or(v, |w| better(v, w))),
                part if rest.contains(&part) => {}
                part => rest.push(part),
            }
        }
        rest.extend(fixed.map(Px));
        if rest.len() == 1 {
            rest.remove(0)
        } else {
            make(rest)
        }
    }

    /// This length times a number without a unit.
    pub fn times(self, factor: Self) -> Self {
        match (self, factor) {
            (Px(a), Px(b)) => Px(a * b),
            (Part(a), Px(b)) => Part(a * b),
            (Lines(a), Px(b)) if b >= 0.0 => Lines(a * b),
            (a, Px(1.0)) => a,
            (a, b) => Times(Box::new(a), Box::new(b), false),
        }
    }

    /// This length divided by a number without a unit.
    pub fn over(self, divisor: Self) -> Self {
        match (self, divisor) {
            (Px(a), Px(b)) if b != 0.0 => Px(a / b),
            (Part(a), Px(b)) if b != 0.0 => Part(a / b),
            (Lines(a), Px(b)) if b > 0.0 => Lines(a / b),
            (a, Px(1.0)) => a,
            (a, b) => Times(Box::new(a), Box::new(b), true),
        }
    }

    /// The text of the whole value.
    pub fn text(&self) -> String {
        match self {
            Px(v) => px(*v),
            // `0` is a length, which also counts where a percentage has nothing to be a part of.
            Part(0.0) => "0%".into(),
            Part(v) => percent(*v),
            Lines(v) => lines(*v),
            Text(text) => text.clone(),
            Max(_) | Min(_) => self.inner(),
            Sum(_) | Times(..) => format!("calc({})", self.inner()),
        }
    }

    /// The text inside of a function that calculates.
    fn inner(&self) -> String {
        let list = |name: &str, parts: &[Self]| {
            let parts: Vec<_> = parts.iter().map(Self::inner).collect();
            format!("{name}({})", parts.join(","))
        };
        match self {
            Px(0.0) => "0px".into(),
            Part(0.0) => "0%".into(),
            Px(v) => px(*v),
            Part(v) => percent(*v),
            Lines(v) => lines(*v),
            Text(text) => text.clone(),
            Max(parts) => list("max", parts),
            Min(parts) => list("min", parts),
            Sum(parts) => {
                let mut out = String::new();
                for part in parts {
                    let text = part.inner();
                    match text.strip_prefix('-') {
                        _ if out.is_empty() => out = text,
                        Some(positive) => out = format!("{out} - {positive}"),
                        None => out = format!("{out} + {text}"),
                    }
                }
                out
            }
            Times(a, b, divided) => {
                let a = match **a {
                    Sum(_) => format!("({})", a.inner()),
                    _ => a.inner(),
                };
                let b = match &**b {
                    Px(v) => number(*v),
                    b => b.inner(),
                };
                format!("{a}{}{b}", if *divided { '/' } else { '*' })
            }
        }
    }
}

/// So many lines of the font.
fn lines(count: f64) -> String {
    format!("{}lh", number(count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_what_is_known() {
        let a = || Text("var(--a)".into());
        assert_eq!(Length::sum([Px(8.0), Px(4.0)]), Px(12.0));
        assert_eq!(
            Length::sum([Px(8.0), a(), Px(-10.0)]).text(),
            "calc(var(--a) - 2px)"
        );
        assert_eq!(Length::sum([a(), Px(0.0)]).text(), "var(--a)");
        assert_eq!(Length::sum([]).text(), "0");
        assert_eq!(
            Length::max([Px(8.0), a(), Px(0.0)]).text(),
            "max(var(--a),8px)"
        );
        assert_eq!(Length::max([a(), Px(0.0)]).text(), "max(var(--a),0px)");
        assert_eq!(Length::min([Px(3.0)]).text(), "3px");
        assert_eq!(Length::max([Lines(1.0), Px(0.0)]).text(), "1lh");
        assert_eq!(Length::max([Lines(1.0), Px(8.0)]).text(), "max(1lh,8px)");
        let framed = Length::sum([Lines(1.0), Px(8.0)]);
        assert_eq!(Length::max([framed, Px(8.0)]).text(), "calc(1lh + 8px)");
        assert_eq!(Lines(1.0).times(Px(0.5)).text(), ".5lh");
        let sum = Length::sum([a(), Px(2.0)]);
        assert_eq!(
            sum.clone().times(Px(0.5)).text(),
            "calc((var(--a) + 2px)*.5)"
        );
        assert_eq!(sum.over(Px(1.0)).text(), "calc(var(--a) + 2px)");
        assert_eq!(Part(0.5).times(Px(0.5)).text(), "25%");
        assert_eq!(Part(0.0).text(), "0%");
        assert_eq!(
            a().over(Text("var(--r)".into())).text(),
            "calc(var(--a)/var(--r))"
        );
    }
}
