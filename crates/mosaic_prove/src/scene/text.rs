//! What is inside of nodes: texts, pictures and icons.

use std::rc::Rc;

use mosaic_abi::{NodeKind, Overflow, PropId, TextWrap};
use mosaic_ir::{Node, TypeTable, View};
use mosaic_solver::{Formula, Term};

use super::{At, Layer, Settings};
use crate::boxes::{Cases, Content, Lines, TextBox};
use crate::exec::Machine;
use crate::math::{Range, is_false, is_true};
use crate::scope::Scope;
use crate::text::{Font, Text, Widths};
use crate::value::{Fragment, Value};

/// How different a font may be in different cases before its width is any.
const MOST_FONTS: usize = 16;

/// The input that says how many lines the text in a field has after the first, at the end of the path of the field.
pub(crate) const MORE_LINES: &str = "more_lines";

/// Values that go from a node to those inside.
#[derive(Clone, Debug)]
pub struct Inherited {
    /// The color of text.
    pub color: Value,
    /// A `Font`.
    pub font: Value,
}

/// A part of a paragraph.
struct Piece {
    when: Formula,
    text: Text,
    font: Value,
    /// It may be told to stay on one line.
    is_held: bool,
}

/// The parts of a `Font` that decide how wide a text is, each with when it is that font.
type Fonts = Vec<(Formula, Rc<str>)>;

impl Machine<'_> {
    /// What the outermost view inherits, and that of a part with a theme of its own.
    pub(super) fn window_look(&mut self) -> Inherited {
        let token = |m: &mut Self, name: &str| {
            let tokens = m.program.tokens.iter_enumerated();
            let id = tokens.into_iter().find(|(_, t)| t.name == name)?.0;
            Some(m.token_at(None, id))
        };
        let color = token(self, "color.text").unwrap_or(Value::Num(0xff.into()));
        let font = token(self, "font.body").unwrap_or_else(|| {
            Value::parts(vec![
                Value::string("system"),
                Value::Num(16.into()),
                Value::Num(24.into()),
                Value::Num(400.into()),
                Value::Num(0.into()),
                Value::truth(false),
                Value::truth(false),
            ])
        });
        Inherited { color, font }
    }

    /// What the nodes in a node inherit.
    pub(super) fn inherit(&mut self, around: &Inherited, s: &Settings) -> Inherited {
        let mut one = |prop, before: &Value| match s.get(prop) {
            Some(own) => self.join(&own.set, own.value.clone(), before.clone()),
            None => before.clone(),
        };
        Inherited {
            color: one(PropId::Color, &around.color),
            font: one(PropId::Font, &around.font),
        }
    }

    /// The parts of a font: family, size, line, weight, tracking, italic, tabular, ligatures.
    fn font_part(&mut self, font: &Value, index: usize) -> Value {
        let ty = match index {
            0 => TypeTable::STR,
            3 => TypeTable::INT,
            5..=7 => TypeTable::BOOL,
            _ => TypeTable::FLOAT,
        };
        self.part(font, index, ty)
    }

    /// The height of a line of a font.
    pub(crate) fn line_of(&mut self, font: &Value) -> Term {
        let line = self.font_part(font, 2);
        let line = self.num(&line);
        self.g
            .cx
            .clamp(line, Some(Term::zero()), Some(100_000.into()))
    }

    /// The fonts that a value can be, as far as widths are concerned.
    fn fonts(&mut self, font: &Value) -> Fonts {
        let mut numbers = Vec::new();
        for index in [1, 3, 4] {
            let part = self.font_part(font, index);
            numbers.push(self.num(&part));
        }
        let mut truths = Vec::new();
        for index in [5, 6, 7] {
            let part = self.font_part(font, index);
            truths.push(self.truth(&part));
        }
        let family = self.font_part(font, 0);
        let family = self.text(&family);
        // Every combination of what the parts can be.
        let mut all = vec![(Formula::TRUE, Vec::<Term>::new())];
        for number in &numbers {
            let choices = self.g.cx.choices(number).filter(|c| c.len() > 1);
            let choices = match choices {
                Some(choices) if all.len() * choices.len() <= MOST_FONTS => choices
                    .into_iter()
                    .map(|(when, value)| (when, Term::from(value)))
                    .collect(),
                _ => vec![(Formula::TRUE, number.clone())],
            };
            all = combined(&all, &choices);
        }
        for truth in &truths {
            let choices = match truth {
                Formula::Const(yes) => vec![(Formula::TRUE, Term::from(i64::from(*yes)))],
                _ => vec![(truth.clone(), 1.into()), (!truth, 0.into())],
            };
            all = combined(&all, &choices);
        }
        let mut fonts = Vec::new();
        for (when, family) in family.alternatives() {
            for (inner, parts) in &all {
                let when = when.clone() & inner;
                if !is_false(&when) {
                    let font = Font {
                        family: family.clone(),
                        parts: parts.clone(),
                    };
                    fonts.push((when, self.texts.font(font)));
                }
            }
        }
        fonts
    }

    /// Natural and least width of a string in one of some fonts. `visible` says which of its lines count.
    fn widths_in(&mut self, text: &Text, fonts: &Fonts, visible: &str) -> Widths {
        let mut result: Option<Widths> = None;
        for (when, font) in fonts.iter().rev() {
            let widths = self.texts.widths(&mut self.g.cx, text, font, visible);
            result = Some(match result {
                None => widths,
                Some(other) => Widths {
                    natural: self.g.cx.ite(when, widths.natural, other.natural),
                    least: self.g.cx.ite(when, widths.least, other.least),
                },
            });
        }
        result.unwrap_or(Widths {
            natural: Term::zero(),
            least: Term::zero(),
        })
    }

    /// What a text shows, and in how many lines at most. 0 is any number.
    pub(super) fn paragraph(
        &mut self,
        s: &Settings,
        inherited: &Inherited,
        spans: Option<(&Node, &Scope, &At)>,
    ) -> (Content, Text) {
        let mut pieces = Vec::new();
        let own = self.string_of(s, PropId::Text);
        if let Some((node, scope, at)) = spans {
            self.pieces(&node.children, scope, &inherited.font, at, &mut pieces);
        }
        let own_fonts = self.fonts(&inherited.font);
        let mut line = self.line_of(&inherited.font);
        let mut ascent = self.ascent(&own_fonts, &line);
        let mut fonts = own_fonts;
        let mixed: Vec<Value> = pieces
            .iter()
            .filter(|piece| !piece.font.is_same(&inherited.font))
            .map(|piece| piece.font.clone())
            .collect();
        let is_held = pieces.iter().any(|piece| piece.is_held);
        let nothing = Text::constant("");
        let text = self.one_of_few(Text::joined(
            [own].into_iter().chain(
                pieces
                    .into_iter()
                    .map(|p| Text::either(&p.when, p.text, nothing.clone())),
            ),
        ));
        if !mixed.is_empty() || is_held {
            // A paragraph in several fonts is like one in a font of its own. So is one with words that stay together, because then a segment
            // can be wider than each word.
            fonts = vec![(Formula::TRUE, self.texts.mixed_font())];
        }
        // Only a font with higher lines makes those of the text higher.
        let mut is_higher = Formula::FALSE;
        for font in &mixed {
            let other = self.line_of(font);
            is_higher = is_higher | self.g.cx.lt(&line, &other);
        }
        if !is_false(&is_higher) {
            let why = self.g.cx.note("the height of a line with several fonts");
            let more = self.g.cx.loose_real(why, Range::from(0));
            line += self.g.cx.only_if(&is_higher, more);
            let other = self.ascent(&fonts, &line);
            ascent = self.g.cx.ite(&is_higher, other, ascent);
        }
        let overflow = self.choice_of(s, PropId::Overflow, Overflow::from_u8, Overflow::Wrap);
        // `.balance` changes neither how many lines there are nor how wide they can be.
        let wrap = self.choice_of(s, PropId::Wrap, TextWrap::from_u8, TextWrap::Auto);
        let is_off = wrap.is(|w| *w == TextWrap::Off);
        let is_clear = is_true(&is_off) || is_false(&is_off);
        // Without `max_lines`, only `.ellipsis` has a limit, which is one line.
        let is_one = matches!(overflow.only(), Some(Overflow::Ellipsis));
        let most = self.number_of(s, PropId::MaxLines, i64::from(is_one).into());
        let most = self.g.cx.positive(most);
        let hard = self.texts.hard_lines(&mut self.g.cx, &text);
        let unlimited = self.g.cx.le(&most, &Term::zero());
        let (widths, lines) = match overflow.only() {
            Some(overflow) if is_clear && (is_true(&unlimited) || is_false(&unlimited)) => {
                let most = (!is_true(&unlimited)).then_some(most);
                self.lines(*overflow, is_true(&is_off), most, &text, &fonts, hard)
            }
            _ => {
                // The kind of the text isn't known, so it is only one that has some lines.
                let widths = self.widths_in(&text, &fonts, "?");
                let wraps = overflow.is(|o| *o == Overflow::Wrap);
                let why = self.g.cx.note("how a text is cut depends on a condition");
                let some = self.g.cx.loose_int(why, Range::from(1));
                self.g.cx.fact(some.le(&hard));
                let natural = widths.natural.clone();
                let least = self.g.cx.ite(&is_off, natural, widths.least);
                let least = self.g.cx.only_if(&wraps, least);
                let widths = Widths { least, ..widths };
                let lines = Lines::Wrap {
                    most: None,
                    hard: some,
                };
                (widths, lines)
            }
        };
        let shown = TextBox::new(widths.natural, widths.least, line, ascent, lines);
        (Content::Text(Rc::new(shown)), text)
    }

    fn lines(
        &mut self,
        overflow: Overflow,
        is_off: bool,
        most: Option<Term>,
        text: &Text,
        fonts: &Fonts,
        hard: Term,
    ) -> (Widths, Lines) {
        let shown = |most: &Option<Term>| match most {
            Some(most) => format!("{most:?}"),
            None => String::new(),
        };
        let mut limited = |most: &Option<Term>, hard: &Term| match most {
            Some(most) => self.g.cx.min([hard.clone(), most.clone()]),
            None => hard.clone(),
        };
        let count = limited(&most, &hard);
        match overflow {
            Overflow::Wrap if is_off => {
                let mut widths = self.widths_in(text, fonts, &shown(&most));
                widths.least = widths.natural.clone();
                (widths, Lines::Hard(count))
            }
            Overflow::Wrap => {
                let widths = self.widths_in(text, fonts, &shown(&most));
                (widths, Lines::Wrap { most, hard })
            }
            Overflow::Ellipsis => {
                let mut widths = self.widths_in(text, fonts, &format!("{}…", shown(&most)));
                widths.least = Term::zero();
                let one = match &most {
                    Some(most) => self.g.cx.le(most, &1.into()),
                    None => Formula::FALSE,
                };
                let lines = if is_true(&one) {
                    Lines::One
                } else if is_off {
                    Lines::Hard(count)
                } else {
                    Lines::Wrap { most, hard }
                };
                (widths, lines)
            }
            Overflow::Clip => {
                let mut widths = self.widths_in(text, fonts, &shown(&most));
                widths.least = Term::zero();
                (widths, Lines::Hard(count))
            }
        }
    }

    /// The distance from the top of a line to its baseline. The drawing of a font decides it, so it can be anything in a line.
    fn ascent(&mut self, fonts: &Fonts, line: &Term) -> Term {
        let mut result: Option<Term> = None;
        for (when, font) in fonts.iter().rev() {
            let ascent = self.texts.ascent(&mut self.g.cx, font, line);
            result = Some(match result {
                None => ascent,
                Some(other) => self.g.cx.ite(when, ascent, other),
            });
        }
        result.unwrap_or_default()
    }

    /// The spans of a paragraph.
    fn pieces(
        &mut self,
        views: &[View],
        scope: &Scope,
        font: &Value,
        at: &At,
        out: &mut Vec<Piece>,
    ) {
        for view in views {
            if is_false(&at.when) {
                continue;
            }
            match view {
                View::Node(node) => {
                    let layer = Layer {
                        attrs: &node.attrs,
                        rules: &node.rules,
                        handlers: &node.handlers,
                        gestures: &[],
                        scope: Some(scope.clone()),
                        locals: &[],
                    };
                    let look = self.look(&[layer], &format!("{}span", at.prefix), at);
                    let text = self.string_of(&look.settings, PropId::Text);
                    let font = match look.settings.get(PropId::Font) {
                        Some(own) => self.join(&own.set, own.value.clone(), font.clone()),
                        None => font.clone(),
                    };
                    let wrap = self.choice_of(
                        &look.settings,
                        PropId::Wrap,
                        TextWrap::from_u8,
                        TextWrap::Auto,
                    );
                    out.push(Piece {
                        when: at.when.clone(),
                        text,
                        font: font.clone(),
                        is_held: !is_false(&wrap.is(|w| *w == TextWrap::Off)),
                    });
                    self.pieces(&node.children, scope, &font, at, out);
                }
                View::If { .. } | View::Match { .. } => {
                    let mut parts = Vec::new();
                    self.branches(view, scope, at, &mut |m, inner, at| {
                        let block = inner.0.block;
                        let views = &m.program.comps[inner.instance().comp].blocks[block].views;
                        m.pieces(views, inner, font, at, &mut parts);
                    });
                    out.extend(parts);
                }
                View::Slot { value, .. } => {
                    let value = self.seen_code(value, Some(scope), at);
                    let text = match self.settle(&value) {
                        Value::View(view) => match &*view {
                            Fragment::Text(text) => text.clone(),
                            _ => self.any_text(),
                        },
                        _ => self.any_text(),
                    };
                    out.push(Piece {
                        when: at.when.clone(),
                        text,
                        font: font.clone(),
                        is_held: false,
                    });
                }
                _ => {
                    self.not_followed(at, "a text whose parts come from a list or a component");
                    let text = self.any_text();
                    out.push(Piece {
                        when: at.when.clone(),
                        text,
                        font: font.clone(),
                        is_held: false,
                    });
                }
            }
        }
    }

    fn any_text(&mut self) -> Text {
        self.texts.unknown(&mut self.g.cx, "a part of a text")
    }

    /// What a node shows besides its children.
    pub(super) fn content(
        &mut self,
        node: &Node,
        scope: &Scope,
        s: &Settings,
        inherited: &Inherited,
        path: &str,
        at: &At,
    ) -> (Content, Option<Text>) {
        let content = match node.kind {
            NodeKind::Text => {
                let spans = Some((node, scope, at));
                let (content, text) = self.on_screen(at, |m| m.paragraph(s, inherited, spans));
                return (content, Some(text));
            }
            NodeKind::TextInput => self.on_screen(at, |m| {
                let fonts = m.fonts(&inherited.font);
                let line = m.line_of(&inherited.font);
                let ascent = m.ascent(&fonts, &line);
                let multiline = m.flag(s, PropId::Multiline);
                let lines = if is_false(&multiline) {
                    Lines::One
                } else {
                    // What a person types isn't up to the program, but usually it is the value and has a line for each of its characters
                    // at most.
                    let more = m.outside_value(&format!("{path}.{MORE_LINES}"), TypeTable::INT);
                    let more = m.num(&more);
                    m.g.cx.fact(more.ge(0));
                    let mut most = Term::zero();
                    for shown in [PropId::Value, PropId::Placeholder] {
                        let text = m.string_of(s, shown);
                        most = most + m.texts.count(&mut m.g.cx, &text);
                    }
                    m.g.cx.usual.push(more.le(most));
                    Lines::Fixed(m.g.cx.ite(&multiline, more + 1, 1.into()))
                };
                let zero = Term::zero;
                let shown = TextBox::new(zero(), zero(), line, ascent, lines);
                Content::Field(Rc::new(shown), multiline)
            }),
            NodeKind::Image => {
                let loaded = self.outside_value(&format!("{path}.loaded"), TypeTable::BOOL);
                let loaded = self.truth(&loaded) & s.is_set(PropId::Source);
                let mut size = |name: &str| {
                    let value = self.outside_value(&format!("{path}.{name}"), TypeTable::FLOAT);
                    let value = self.num(&value);
                    let sound = value.gt(0) & value.le(100_000);
                    self.g.cx.fact(loaded.clone().implies(sound));
                    value
                };
                let (width, height) = (size("picture_width"), size("picture_height"));
                Content::Image {
                    loaded,
                    width,
                    height,
                }
            }
            NodeKind::Icon => self.on_screen(at, |m| {
                // As large as the text around it.
                Content::Icon(m.line_of(&inherited.font))
            }),
            NodeKind::SceneView => Content::Scene,
            NodeKind::Platform => Content::Unknown,
            _ => {
                let lazy = self.on_screen(at, |m| m.flag(s, PropId::Lazy));
                if is_false(&lazy) {
                    Content::Nothing
                } else {
                    // Only the items near the visible part are there.
                    Content::Unknown
                }
            }
        };
        (content, None)
    }

    /// The overflow of a node. `.wrap` for one that isn't a text.
    pub(crate) fn overflow_of(&mut self, kind: NodeKind, s: &Settings) -> Cases<Overflow> {
        if kind != NodeKind::Text {
            return Cases::one(Overflow::Wrap);
        }
        self.choice_of(s, PropId::Overflow, Overflow::from_u8, Overflow::Wrap)
    }
}

fn combined(
    all: &[(Formula, Vec<Term>)],
    choices: &[(Formula, Term)],
) -> Vec<(Formula, Vec<Term>)> {
    let mut next = Vec::new();
    for (when, parts) in all {
        for (this, value) in choices {
            let both = when.clone() & this;
            if !is_false(&both) {
                let mut parts = parts.clone();
                parts.push(value.clone());
                next.push((both, parts));
            }
        }
    }
    next
}
