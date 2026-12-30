//! Values of properties, and the style that layout sees.

use std::rc::Rc;

use mosaic_abi::{Align, Anchor, Axis, Justify, NodeKind, PropId, Sticky};
use mosaic_ir::{Attr, Ty, TyId};
use mosaic_solver::{Formula, Term};

use crate::boxes::{Cases, Ext, Limit, Sides, Style, Tracks, gaps_around};
use crate::exec::Machine;
use crate::math::{Range, is_false, is_true};
use crate::text::Text;
use crate::value::{Case, List, Value};

/// The limits, with the property that has the whole value of one that isn't a length.
const LIMITS: [(PropId, PropId); 4] = [
    (PropId::MinWidth, PropId::MinWidthSize),
    (PropId::MaxWidth, PropId::MaxWidthSize),
    (PropId::MinHeight, PropId::MinHeightSize),
    (PropId::MaxHeight, PropId::MaxHeightSize),
];

fn is_limit(prop: PropId) -> bool {
    LIMITS.iter().any(|(number, _)| *number == prop)
}

/// The property with the whole value of a limit. Any other property itself.
pub(super) fn size_of(limit: PropId) -> PropId {
    let found = LIMITS.iter().find(|(number, _)| *number == limit);
    found.map_or(limit, |(_, size)| *size)
}

/// Whether another of the properties says the same and more: the number of a limit that isn't a length is only there to say that it is none.
pub(super) fn is_said_by_another(prop: PropId, attrs: &[Attr]) -> bool {
    is_limit(prop) && attrs.iter().any(|attr| attr.prop == size_of(prop))
}

/// A length as a case of `Extent`.
fn length(value: Value) -> Case {
    Case {
        when: Formula::TRUE,
        tag: 3,
        parts: vec![value],
    }
}

/// The value of a property, where it is set.
#[derive(Clone, Debug)]
pub struct Setting {
    /// Something sets it.
    pub set: Formula,
    /// Its value then.
    pub value: Value,
}

/// The properties that something sets, whatever the conditions.
#[derive(Clone, Debug, Default)]
pub struct Settings(Vec<(PropId, Setting)>);

impl Settings {
    /// Only a text.
    pub fn of_text(text: Text) -> Self {
        let setting = Setting {
            set: Formula::TRUE,
            value: Value::Str(text),
        };
        Self(vec![(PropId::Text, setting)])
    }

    /// What is known about a property. `None` if nothing sets it.
    pub fn get(&self, prop: PropId) -> Option<&Setting> {
        let found = self.0.iter().find(|(p, _)| *p == prop)?;
        Some(&found.1)
    }

    /// Whether a property is set in every case.
    pub fn is_always_set(&self, prop: PropId) -> bool {
        self.get(prop).is_some_and(|s| is_true(&s.set))
    }

    /// Whether a property is set.
    pub fn is_set(&self, prop: PropId) -> Formula {
        self.get(prop).map_or(Formula::FALSE, |s| s.set.clone())
    }
}

impl Machine<'_> {
    /// Puts a value on top of what a property has, where `when` holds. `none` leaves what is below.
    pub(super) fn apply(
        &mut self,
        settings: &mut Settings,
        prop: PropId,
        value: Value,
        ty: TyId,
        when: &Formula,
    ) {
        let (when, value) = if let Ty::Optional(_) = self.base(ty) {
            let (some, parts) = self.case_of(&value, 1);
            let Some(value) = parts.into_iter().next() else {
                return;
            };
            (when.clone() & some, value)
        } else {
            (when.clone(), value)
        };
        if is_false(&when) {
            return;
        }
        if is_limit(prop) && settings.get(size_of(prop)).is_some() {
            let length = Value::Cases(Rc::new(vec![length(value.clone())]));
            self.put(settings, size_of(prop), length, when.clone());
        }
        // What was a length before is one where the new limit doesn't count.
        let number = LIMITS.iter().find(|(_, size)| *size == prop);
        if let (Some((number, _)), None) = (number, settings.get(prop))
            && let Some(old) = settings.get(*number).cloned()
        {
            let value = Value::Cases(Rc::new(vec![length(old.value)]));
            let set = old.set;
            settings.0.push((prop, Setting { set, value }));
        }
        self.put(settings, prop, value, when);
    }

    fn put(&mut self, settings: &mut Settings, prop: PropId, value: Value, when: Formula) {
        let new = match settings.0.iter().position(|(p, _)| *p == prop) {
            Some(index) => {
                let old = settings.0.remove(index).1;
                Setting {
                    set: old.set | &when,
                    value: self.join(&when, value, old.value),
                }
            }
            None => Setting { set: when, value },
        };
        settings.0.push((prop, new));
    }

    /// A property of type `bool`, or `checked`, which counts if it is `on`.
    pub fn flag(&mut self, settings: &Settings, prop: PropId) -> Formula {
        let Some(setting) = settings.get(prop) else {
            return Formula::FALSE;
        };
        let holds = if prop == PropId::Checked {
            self.case_of(&setting.value, mosaic_abi::Tristate::On as u32)
                .0
        } else {
            self.truth(&setting.value)
        };
        setting.set.clone() & holds
    }

    /// A property that is a number.
    pub fn number_of(&mut self, settings: &Settings, prop: PropId, otherwise: Term) -> Term {
        let Some(setting) = settings.get(prop) else {
            return otherwise;
        };
        let value = self.num(&setting.value);
        self.g.cx.ite(&setting.set, value, otherwise)
    }

    /// A property that is an enum of the scene.
    pub fn choice_of<T: Clone + PartialEq>(
        &mut self,
        settings: &Settings,
        prop: PropId,
        of: fn(u8) -> Option<T>,
        otherwise: T,
    ) -> Cases<T> {
        let Some(setting) = settings.get(prop) else {
            return Cases::one(otherwise);
        };
        let mut all = vec![(!&setting.set, otherwise)];
        for case in self.cases(&setting.value).iter() {
            if let Some(value) = u8::try_from(case.tag).ok().and_then(of) {
                all.push((setting.set.clone() & &case.when, value));
            }
        }
        Cases::new(all).merged()
    }

    /// The text of a property, `""` without one.
    pub fn string_of(&mut self, settings: &Settings, prop: PropId) -> Text {
        let empty = Text::constant("");
        let Some(setting) = settings.get(prop) else {
            return empty;
        };
        let text = self.text(&setting.value);
        Text::either(&setting.set, text, empty)
    }

    fn length_of(&mut self, settings: &Settings, prop: PropId) -> Term {
        let length = self.number_of(settings, prop, Term::zero());
        self.g.cx.positive(length)
    }

    /// A limit of a view of this kind. Where it can be something else than a length, `apply` has put all of it into the second property.
    fn limit_of(&mut self, kind: NodeKind, settings: &Settings, prop: PropId) -> Limit {
        if let Some(setting) = settings.get(size_of(prop)) {
            let sizes = self.extent(&setting.value);
            let part = sizes.is(|size| matches!(size, Ext::Part(_)));
            let hug = sizes.is(|size| *size == Ext::Hug);
            let is_width = matches!(prop, PropId::MinWidth | PropId::MaxWidth);
            // Whether a height has a part depends on whether the one around is given, and the room of a layer isn't what its content goes by.
            if !is_width && !is_false(&(part.clone() | &hug))
                || kind == NodeKind::Layer && !is_false(&hug)
            {
                // There may be any limit, or none.
                let why = self.g.cx.note("a limit that isn't a length");
                let value = self.g.cx.loose_real(why, Range::from(0));
                return Limit::length(self.g.cx.loose_truth(why), value);
            }
            let none = sizes.is(|size| matches!(size, Ext::Auto | Ext::Fill(_)));
            let value = self.g.pick(&sizes, |_, size| match size {
                Ext::Px(value) | Ext::Part(value) => value.clone(),
                Ext::Auto | Ext::Hug | Ext::Fill(_) => Term::zero(),
            });
            return Limit {
                set: setting.set.clone() & !none,
                value,
                part,
                hug,
            };
        }
        self.optional_length(settings, prop)
    }

    /// A length that can be missing.
    fn optional_length(&mut self, settings: &Settings, prop: PropId) -> Limit {
        let Some(setting) = settings.get(prop) else {
            return Limit::unset();
        };
        let value = self.num(&setting.value);
        Limit::length(setting.set.clone(), self.g.cx.positive(value))
    }

    fn extent(&mut self, value: &Value) -> Cases<Ext> {
        let mut all = Vec::new();
        for case in self.cases(value).iter() {
            let mut number = || match case.parts.first() {
                Some(part) => {
                    let value = self.num(part);
                    self.g.cx.positive(value)
                }
                None => Term::zero(),
            };
            let ext = match case.tag {
                1 => Ext::Hug,
                2 => Ext::Fill(number()),
                3 => Ext::Px(number()),
                4 => Ext::Part(number()),
                _ => Ext::Auto,
            };
            all.push((case.when.clone(), ext));
        }
        if all.is_empty() {
            return Cases::default();
        }
        Cases::new(all)
    }

    fn extent_of(&mut self, settings: &Settings, prop: PropId) -> Cases<Ext> {
        let Some(setting) = settings.get(prop) else {
            return Cases::default();
        };
        let set = self.extent(&setting.value);
        Cases::split(&setting.set, || set, Cases::default)
    }

    fn span_of(&mut self, settings: &Settings, prop: PropId) -> Cases<u16> {
        let Some(setting) = settings.get(prop) else {
            return Cases::one(1);
        };
        let span = self.number_of(settings, prop, 1.into());
        let span = self.g.cx.clamp(span, Some(1.into()), Some(1000.into()));
        match self.g.cx.choices(&span) {
            Some(all) if all.len() <= 8 => {
                let whole = |v: &mosaic_solver::Rational| v.to_i64().unwrap_or(1) as u16;
                Cases::new(all.iter().map(|(when, v)| (when.clone(), whole(v))))
            }
            _ => {
                // More than one column is all that layout can use of a number that isn't known.
                let one = self.g.cx.le(&span, &1.into());
                let _ = setting;
                Cases::either(&one, 1, u16::MAX)
            }
        }
    }

    fn tracks_of(&mut self, settings: &Settings) -> Cases<Tracks> {
        let Some(setting) = settings.get(PropId::Columns) else {
            return Cases::default();
        };
        let setting = setting.clone();
        let mut all = vec![(!&setting.set, Tracks::default())];
        for case in self.cases(&setting.value).iter() {
            let when = setting.set.clone() & &case.when;
            let Some(part) = case.parts.first() else {
                continue;
            };
            match case.tag {
                0 => {
                    let count = self.num(part);
                    let count = self.g.cx.clamp(count, Some(1.into()), Some(1000.into()));
                    all.extend(self.counts(&when, &count));
                }
                1 | 3 => {
                    let least = self.num(part);
                    let least = self.g.cx.positive(least);
                    for (this, most) in self.most_columns(&when, case.parts.get(1)) {
                        let tracks = Tracks::Fit {
                            least: least.clone(),
                            most,
                            fills: case.tag == 3,
                        };
                        all.push((when.clone() & this, tracks));
                    }
                }
                _ => {
                    let list = self.settle(part);
                    let Value::List(List::Known(items)) = list else {
                        // Columns that aren't known are as good as any number of them.
                        let why = self.g.cx.note("the columns of a grid");
                        let count = self.g.cx.loose_int(why, Range::new(1, 1000));
                        all.extend(self.counts(&when, &count));
                        self.issue_outside(&when, "columns that depend on a list");
                        continue;
                    };
                    let tracks = items.iter().map(|item| self.extent(item)).collect();
                    all.push((when, Tracks::List(tracks)));
                }
            }
        }
        Cases::new(all)
    }

    /// The greatest number of columns, if there is one.
    fn most_columns(
        &mut self,
        when: &Formula,
        most: Option<&Value>,
    ) -> Vec<(Formula, Option<u16>)> {
        let Some(most) = most else {
            return vec![(Formula::TRUE, None)];
        };
        let most = self.num(most);
        match self.g.cx.choices(&most) {
            Some(all) if all.len() <= 8 => {
                let limit = |v: &mosaic_solver::Rational| {
                    let limit = v.to_i64().filter(|n| *n > 0)?;
                    u16::try_from(limit).ok()
                };
                let all = all.iter().map(|(this, v)| (this.clone(), limit(v)));
                all.collect()
            }
            _ => {
                self.issue_outside(when, "a greatest number of columns that isn't known");
                vec![(Formula::TRUE, None)]
            }
        }
    }

    fn rows_of(&mut self, settings: &Settings) -> Cases<Vec<Cases<Ext>>> {
        let Some(setting) = settings.get(PropId::Rows) else {
            return Cases::default();
        };
        let setting = setting.clone();
        let mut all = vec![(!&setting.set, Vec::new())];
        for case in self.cases(&setting.value).iter() {
            let when = setting.set.clone() & &case.when;
            let Some(part) = case.parts.first() else {
                continue;
            };
            let Value::List(List::Known(items)) = self.settle(part) else {
                self.issue_outside(&when, "rows that depend on a list");
                all.push((when, Vec::new()));
                continue;
            };
            let rows = items.iter().map(|item| self.extent(item)).collect();
            all.push((when, rows));
        }
        Cases::new(all)
    }

    fn issue_outside(&mut self, when: &Formula, what: &str) {
        self.outside_if(when.clone(), what);
    }

    /// A number of columns that isn't constant, as one case for each up to 24.
    fn counts(&mut self, when: &Formula, count: &Term) -> Vec<(Formula, Tracks)> {
        const MOST: i64 = 24;
        if let Some(all) = self.g.cx.choices(count)
            && all.len() <= MOST as usize
        {
            let whole = |v: &mosaic_solver::Rational| v.to_i64().unwrap_or(1) as u16;
            return all
                .into_iter()
                .map(|(this, v)| (when.clone() & this, Tracks::Count(whole(&v))))
                .collect();
        }
        let mut all = Vec::new();
        for n in 1..=MOST {
            let this = self.g.cx.eq(count, &n.into());
            all.push((when.clone() & this, Tracks::Count(n as u16)));
        }
        let more = when.clone() & self.g.cx.lt(&MOST.into(), count);
        self.issue_outside(&more, "a grid with more than 24 columns");
        all.push((more, Tracks::Count(MOST as u16 + 1)));
        all
    }

    /// The direction that a view gives itself: whether it does, and whether it is from right to left.
    fn direction_of(&mut self, settings: &Settings) -> Option<[Formula; 2]> {
        let setting = settings.get(PropId::Direction)?.clone();
        self.g.window_rtl = self.window_rtl();
        Some([setting.set, self.case_of(&setting.value, 1).0])
    }

    /// The style that layout sees.
    pub(super) fn layout_style(&mut self, kind: NodeKind, s: &Settings) -> Style {
        use PropId as P;
        let sides = |m: &mut Self, [top, end, bottom, start]: [PropId; 4]| Sides {
            top: m.length_of(s, top),
            end: m.length_of(s, end),
            bottom: m.length_of(s, bottom),
            start: m.length_of(s, start),
        };
        let some = |of: fn(u8) -> Option<Align>| of;
        let mut style = Style {
            width: self.extent_of(s, P::Width),
            height: self.extent_of(s, P::Height),
            min_width: self.limit_of(kind, s, P::MinWidth),
            max_width: self.limit_of(kind, s, P::MaxWidth),
            min_height: self.limit_of(kind, s, P::MinHeight),
            max_height: self.limit_of(kind, s, P::MaxHeight),
            fill: self.length_of(s, P::Fill),
            aspect: self.length_of(s, P::Aspect),
            pad: sides(self, [P::PadTop, P::PadEnd, P::PadBottom, P::PadStart]),
            border: sides(
                self,
                [P::BorderTop, P::BorderEnd, P::BorderBottom, P::BorderStart],
            ),
            gap: self.length_of(s, P::Gap),
            column_span: self.span_of(s, P::ColumnSpan),
            row_span: self.span_of(s, P::RowSpan),
            align_self: self.align(s, P::AlignSelf, some(Align::from_u8)),
            sticky: self.choice_of(s, P::Sticky, Sticky::from_u8, Sticky::Off),
            offset_x: self.number_of(s, P::OffsetX, Term::zero()),
            clip: self.flag(s, P::Clip),
            offset_y: self.number_of(s, P::OffsetY, Term::zero()),
            offset_x_part: self.number_of(s, P::OffsetXPart, Term::zero()),
            offset_y_part: self.number_of(s, P::OffsetYPart, Term::zero()),
            rtl: self.direction_of(s),
            ..Style::default()
        };
        if !matches!(kind, NodeKind::Text | NodeKind::Image | NodeKind::Icon) {
            style.line_gap = self.optional_length(s, P::LineGap);
            style.align = self.align(s, P::Align, some(Align::from_u8));
            style.justify = self.choice_of(s, P::Justify, Justify::from_u8, Justify::Start);
            style.axis = self.choice_of(s, P::Axis, Axis::from_u8, Axis::Vertical);
            style.anchor = self.choice_of(s, P::Anchor, Anchor::from_u8, Anchor::Window);
            style.beside = style.anchor.is(|anchor| gaps_around(*anchor) == (0, 0));
            style.columns = self.tracks_of(s);
            style.rows = self.rows_of(s);
        }
        style
    }

    /// Where children go. Unset isn't the same as any value.
    fn align(
        &mut self,
        settings: &Settings,
        prop: PropId,
        of: fn(u8) -> Option<Align>,
    ) -> Cases<Option<Align>> {
        let Some(setting) = settings.get(prop) else {
            return Cases::one(None);
        };
        let set = setting.set.clone();
        let some = self.choice_of(settings, prop, of, Align::Start);
        Cases::split(&set, || some.map(|a| Some(*a)), || Cases::one(None)).merged()
    }
}
