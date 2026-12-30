//! Static data for the scene: styles, constants, tokens and themes.

use std::fmt::Write;

use mosaic_abi::{Interaction, PropId, ValueKind};
use mosaic_base::{Idx, IndexVec};
use mosaic_ir::style::{Cond, Constant, Style, StyleValue, Styles};
use mosaic_ir::{Const, Conversion, Expr, ExprKind, Program, ThemeId, TokenId, Ty};

use crate::code::constant::float32;
use crate::context::Cx;
use crate::items::Needs;
use crate::maps::HashMap;
use crate::names;

/// Constants and tokens in the order of their numbers. They are found before anything is written, so that every file has the same numbers.
pub(crate) struct Sheet {
    /// Values that don't fit into a `mos_prop`.
    pub constants: Vec<(Constant, ValueKind)>,
    numbers: HashMap<Constant, u32>,
    /// Tokens that a style names, and whether it is for a thing in space, which has all values as numbers.
    pub tokens: Vec<(TokenId, bool)>,
    /// `T_color_surface`
    pub token_names: IndexVec<TokenId, String>,
    /// How the scene looks at each token, for its value in a theme.
    kinds: HashMap<(TokenId, bool), ValueKind>,
    pub rows: Rows,
}

/// The values of all tokens in all themes, as `mos_theme` says. Each row is there once.
#[derive(Default)]
pub(crate) struct Rows {
    pub entries: Vec<String>,
    /// For each theme that the program can show: where its row begins, and `mos_theme.sized`.
    pub places: Vec<Option<(usize, usize)>>,
    /// `mos_app.first_sized`. 0 if there is one kind of row.
    pub first_sized: usize,
}

impl Rows {
    /// `themes` has the values of each theme that the program can show. Its themes come again after `sizes` of them for each of
    /// [`mosaic_abi::TEXT_SIZES`], and then all of these for more contrast. Without sizes, the second ones are those for more contrast.
    ///
    /// Colors are the same in all sizes, and sizes in all colors, so two kinds of rows are fewer values than one for each combination. Where they aren't,
    /// there is one kind. The first result says which token gets each number.
    fn new(themes: &[Option<Vec<String>>], sizes: usize) -> (Vec<usize>, Self) {
        let count = themes.iter().flatten().next().map_or(0, Vec::len);
        let all = sizes * mosaic_abi::TEXT_SIZES.len();
        let changes = |token: &usize| {
            themes.iter().enumerate().any(|(at, theme)| {
                let usual = at.checked_div(all).map(|set| set * all + at % sizes);
                match (theme, usual.and_then(|usual| themes[usual].as_ref())) {
                    (Some(theme), Some(usual)) => theme[*token] != usual[*token],
                    _ => false,
                }
            })
        };
        let (mut order, sized): (Vec<_>, Vec<_>) = (0..count).partition(|token| !changes(token));
        let first_sized = order.len();
        order.extend(sized);
        let split = Self::shared(themes, &order, first_sized);
        let usual: Vec<usize> = (0..count).collect();
        let whole = Self::shared(themes, &usual, 0);
        let fits = |(_, sized): &(usize, usize)| u16::try_from(*sized).is_ok();
        if split.entries.len() < whole.entries.len() && split.places.iter().flatten().all(fits) {
            (order, split)
        } else {
            (usual, whole)
        }
    }

    fn shared(themes: &[Option<Vec<String>>], order: &[usize], first_sized: usize) -> Self {
        let mut entries = Vec::new();
        let mut add = |tokens: &[usize]| -> Vec<Option<usize>> {
            let mut known = HashMap::default();
            let mut place = |theme: &Vec<String>| {
                let row: Vec<String> = tokens.iter().map(|token| theme[*token].clone()).collect();
                *known.entry(row).or_insert_with_key(|row| {
                    entries.extend_from_slice(row);
                    entries.len() - row.len()
                })
            };
            (themes.iter())
                .map(|theme| theme.as_ref().map(&mut place))
                .collect()
        };
        let (first, rest) = order.split_at(first_sized);
        let (first, rest) = (add(first), add(rest));
        let place = |(first, rest): (Option<usize>, Option<usize>)| match first_sized {
            0 => Some((rest?, 0)),
            // All rows of the second kind are behind those of the first.
            _ => Some((first?, rest? - first? - first_sized)),
        };
        Self {
            entries,
            places: first.into_iter().zip(rest).map(place).collect(),
            first_sized,
        }
    }
}

/// A value that isn't wrapped into types any more.
pub(super) fn bare(mut e: &Expr) -> &Expr {
    while let ExprKind::Some(of)
    | ExprKind::Convert(Conversion::Wrap | Conversion::Refine | Conversion::Retag, of) =
        &e.kind
    {
        e = of;
    }
    e
}

/// All numbers in a constant, as [`ValueKind::Numbers`] says.
fn flat(e: &Expr, out: &mut Vec<f64>) {
    let e = bare(e);
    match &e.kind {
        ExprKind::Const(Const::Bool(on)) => out.push(f64::from(u8::from(*on))),
        ExprKind::Const(Const::Int(n)) => out.push(*n as f64),
        ExprKind::Const(Const::Float(x)) => out.push(*x),
        ExprKind::Const(Const::Color(color)) => {
            let parts = color.to_be_bytes();
            out.extend(parts.map(|part| f64::from(f32::from(part) / 255.0)));
        }
        ExprKind::Const(Const::Bytes(bytes)) => {
            out.push(bytes.len() as f64);
            out.extend(bytes.iter().map(|byte| f64::from(*byte)));
        }
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) => {
            parts.iter().for_each(|part| flat(part, out));
        }
        ExprKind::List(items) => {
            out.push(items.len() as f64);
            items.iter().for_each(|item| flat(item, out));
        }
        ExprKind::Variant(case, parts) => {
            out.push(f64::from(*case));
            parts.iter().for_each(|part| flat(part, out));
        }
        // The checker lets nothing else into these properties.
        _ => {}
    }
}

/// Whether a value fits into a `mos_prop`.
fn is_small(kind: ValueKind, e: &Expr) -> bool {
    match kind {
        ValueKind::F32
        | ValueKind::I32
        | ValueKind::Bool
        | ValueKind::Enum
        | ValueKind::Color
        | ValueKind::Extent => true,
        ValueKind::Paint => {
            matches!(&bare(e).kind, ExprKind::Const(Const::Color(_)))
                || matches!(&bare(e).kind, ExprKind::Variant(0, parts) if parts.len() == 1)
        }
        ValueKind::Tracks => matches!(&bare(e).kind, ExprKind::Variant(0, _)),
        _ => false,
    }
}

/// The bits of a number, boolean, enum or color.
fn number(e: &Expr) -> String {
    match &bare(e).kind {
        ExprKind::Const(Const::Bool(on)) => u32::from(*on).to_string(),
        ExprKind::Const(Const::Int(n)) => n.to_string(),
        ExprKind::Const(Const::Color(color)) => format!("0x{color:08X}"),
        ExprKind::Const(Const::Float(x)) => format!("{x}"),
        ExprKind::Variant(0, parts) if parts.len() == 1 => number(&parts[0]),
        ExprKind::Variant(case, _) => case.to_string(),
        _ => "0".into(),
    }
}

fn float_of(e: &Expr) -> f64 {
    match &bare(e).kind {
        ExprKind::Const(Const::Float(x)) => *x,
        ExprKind::Const(Const::Int(n)) => *n as f64,
        _ => 0.0,
    }
}

impl Sheet {
    /// Looks at all styles and what they need of the themes. `used` are the themes that the program can show, and `sizes` is how many it has for one size of text, or 0.
    pub fn new(
        program: &Program,
        styles: &Styles,
        extra: &[(TokenId, bool)],
        used: &[bool],
        sizes: usize,
    ) -> Self {
        let mut sheet = Self {
            constants: Vec::new(),
            numbers: HashMap::default(),
            tokens: Vec::new(),
            token_names: IndexVec::new(),
            kinds: HashMap::default(),
            rows: Rows::default(),
        };
        let mut taken = names::Names::default();
        for token in &program.tokens {
            let name = format!("T_{}", names::plain(token.name.as_str()));
            sheet.token_names.push(taken.unique(name));
        }
        for style in styles.list() {
            let rules = style.rules.iter().flat_map(|r| &r.values);
            for (prop, value) in style.base.iter().chain(rules) {
                match value {
                    StyleValue::Const(value) => sheet.add_constant(value, prop.kind()),
                    StyleValue::Token(token) => sheet.add_token(*token, prop.kind()),
                    StyleValue::Slot(_) => {}
                }
            }
        }
        for (token, in_space) in extra {
            let kind = match in_space {
                true => ValueKind::Numbers,
                false => kind_of(program, program.tokens[*token].ty),
            };
            sheet.add_token(*token, kind);
        }
        sheet.tokens.sort_unstable();
        for theme in &program.themes {
            for token in sheet.tokens.clone() {
                let kind = sheet.kinds[&token];
                if let Some(value) = Constant::new(bare(&theme.values[token.0])) {
                    sheet.add_constant(&value, kind);
                }
            }
        }
        let is_there = |id: &ThemeId| used[id.index()] && !sheet.tokens.is_empty();
        let themes: Vec<_> = (program.themes.indices())
            .map(|id| is_there(&id).then(|| sheet.values(program, id)))
            .collect();
        let (order, rows) = Rows::new(&themes, sizes);
        sheet.tokens = order.iter().map(|at| sheet.tokens[*at]).collect();
        sheet.rows = rows;
        sheet
    }

    /// The name of the number of a token in the tables of themes.
    pub fn entry(&self, (token, in_space): (TokenId, bool)) -> String {
        let end = if in_space { "_in_space" } else { "" };
        format!("{}{end}", self.token_names[token])
    }

    fn add_token(&mut self, token: TokenId, kind: ValueKind) {
        let token = (token, kind == ValueKind::Numbers);
        let known = self.kinds.entry(token).or_insert_with(|| {
            self.tokens.push(token);
            kind
        });
        // A length as an extent is a number too, and a color as a paint.
        if matches!(known, ValueKind::Extent | ValueKind::Paint) {
            *known = kind;
        }
    }

    fn add_constant(&mut self, value: &Constant, kind: ValueKind) {
        if matches!(value.expr().kind, ExprKind::None) || is_small(kind, value.expr()) {
            return;
        }
        let next = self.constants.len() as u32;
        self.numbers.entry(value.clone()).or_insert_with(|| {
            self.constants.push((value.clone(), kind));
            next
        });
    }

    /// The number of a constant.
    fn constant(&self, value: &Expr) -> u32 {
        Constant::new(bare(value))
            .or_else(|| Constant::new(value))
            .and_then(|value| self.numbers.get(&value).copied())
            .unwrap_or(0)
    }

    /// `MOS_PROP_F32(MOS_P_GAP, 8.0f)`
    fn prop(&self, name: &str, kind: ValueKind, value: &StyleValue) -> String {
        match value {
            StyleValue::Slot(slot) => format!("MOS_PROP_SLOT({name}, {slot})"),
            StyleValue::Token(token) => {
                let how = if kind == ValueKind::Extent {
                    "MOS_PROP_LENGTH_TOKEN"
                } else {
                    "MOS_PROP_TOKEN"
                };
                let token = self.entry((*token, kind == ValueKind::Numbers));
                format!("{how}({name}, {token})")
            }
            StyleValue::Const(value) => self.value(name, kind, value.expr()),
        }
    }

    fn value(&self, name: &str, kind: ValueKind, value: &Expr) -> String {
        if !is_small(kind, value) {
            let is_motions =
                kind == ValueKind::Motion && matches!(bare(value).kind, ExprKind::Struct(_));
            let how = if is_motions { "MOTIONS" } else { "LARGE" };
            return format!("MOS_PROP_{how}({name}, {})", self.constant(value));
        }
        match kind {
            ValueKind::F32 => format!("MOS_PROP_F32({name}, {})", float32(float_of(value))),
            ValueKind::I32 => format!("MOS_PROP_I32({name}, {})", number(value)),
            ValueKind::Extent => match &bare(value).kind {
                ExprKind::Variant(case, parts) => {
                    const TAGS: [&str; 5] = ["AUTO", "HUG", "WEIGHT", "LENGTH", "PART"];
                    let part = parts.first().map_or(0.0, float_of);
                    format!(
                        "MOS_PROP_EXTENT({name}, MOS_EXTENT_{}, {})",
                        TAGS[*case as usize % 5],
                        float32(part)
                    )
                }
                _ => format!(
                    "MOS_PROP_EXTENT({name}, MOS_EXTENT_LENGTH, {})",
                    float32(float_of(value))
                ),
            },
            _ => format!("MOS_PROP_U32({name}, {})", number(value)),
        }
    }

    /// The tables of a style.
    pub fn define_style(&self, name: &str, style: &Style) -> String {
        let mut text = String::new();
        let props = self.props(&mut text, &format!("{name}_props"), &style.base);
        let mut rules = Vec::new();
        for (i, rule) in style.rules.iter().enumerate() {
            let mut parts = Vec::new();
            cond(&rule.cond, &mut parts);
            _ = writeln!(
                text,
                "static const mos_cond {name}_when_{i}[] = {{{}}};",
                parts.join(", ")
            );
            let values = self.props(&mut text, &format!("{name}_if_{i}"), &rule.values);
            rules.push(format!(
                "{{{name}_when_{i}, {values}, {}}}",
                rule.values.len()
            ));
        }
        let table = if rules.is_empty() {
            "NULL".to_owned()
        } else {
            _ = writeln!(
                text,
                "static const mos_rule {name}_rules[] = {{{}}};",
                rules.join(", ")
            );
            format!("{name}_rules")
        };
        _ = writeln!(
            text,
            "static mos_style {name} = {{{props}, {table}, {}, {}, {}, 0}};",
            style.base.len(),
            rules.len(),
            slot_count(style)
        );
        text
    }

    fn props(&self, text: &mut String, name: &str, values: &[(PropId, StyleValue)]) -> String {
        if values.is_empty() {
            return "NULL".into();
        }
        let all: Vec<String> = values
            .iter()
            .map(|(prop, value)| self.prop(&prop_name(*prop), prop.kind(), value))
            .collect();
        _ = writeln!(
            text,
            "static const mos_prop {name}[] = {{{}}};",
            wrapped(&all)
        );
        name.to_owned()
    }

    /// The numbers of the tokens.
    pub fn token_enum(&self) -> String {
        if self.tokens.is_empty() {
            return String::new();
        }
        let all: Vec<String> = (self.tokens.iter())
            .map(|token| self.entry(*token))
            .collect();
        format!("enum {{{}}};\n", wrapped(&all))
    }

    /// The values of a theme, in the order of the tokens.
    fn values(&self, program: &Program, theme: ThemeId) -> Vec<String> {
        (self.tokens.iter())
            .map(|token| {
                let value = &program.themes[theme].values[token.0];
                match value.kind {
                    // It is unset: a property that nothing has.
                    ExprKind::None => "MOS_PROP_LARGE(0, UINT32_MAX)".into(),
                    _ => self.value("0", self.kinds[token], value),
                }
            })
            .collect()
    }

    /// The constants, and `constants[]`.
    pub fn define_constants(&self, cx: &Cx, needs: &mut Needs) -> String {
        if self.constants.is_empty() {
            return String::new();
        }
        let mut text = String::new();
        let mut all = Vec::new();
        // The library's types that one of the program was compared with.
        let mut compared = Vec::new();
        for (i, (value, kind)) in self.constants.iter().enumerate() {
            let e = value.expr();
            let name = format!("c_{i}");
            if *kind == ValueKind::Numbers {
                let mut numbers = Vec::new();
                flat(e, &mut numbers);
                let texts: Vec<String> = numbers.iter().map(|n| float32(*n)).collect();
                let at = if texts.is_empty() {
                    "NULL".to_owned()
                } else {
                    _ = writeln!(
                        text,
                        "static const float {name}_at[] = {{{}}};",
                        wrapped(&texts)
                    );
                    format!("{name}_at")
                };
                _ = writeln!(
                    text,
                    "static const mos_numbers {name} = {{{at}, {}}};",
                    texts.len()
                );
                all.push(format!("&{name}"));
                continue;
            }
            let mut before = Vec::new();
            let initial = cx.initial(needs, &mut before, &name, e);
            before.iter().for_each(|line| text.push_str(line));
            if *kind == ValueKind::Str {
                all.push(initial);
                continue;
            }
            let c_type = cx.ty(needs, e.ty);
            _ = writeln!(text, "static const {c_type} {name} = {initial};");
            if let Some((_, library)) = super::nodes::by_pointer(*kind, &cx.layouts.get(e.ty).repr)
                && is_aggregate(cx.program, e.ty)
                && !compared.contains(&library)
            {
                compared.push(library);
                _ = writeln!(text, "MOS_SAME_LAYOUT({}, {library});", c_type.trim_end());
            }
            all.push(format!("&{name}"));
        }
        _ = writeln!(
            text,
            "static const void *const constants[] = {{{}}};",
            wrapped(&all)
        );
        text
    }

    /// The number of a token plus 1, or 0 when nothing names it.
    pub fn number_of(&self, program: &Program, name: &str) -> String {
        (self.tokens.iter())
            .find(|(t, in_space)| !in_space && program.tokens[*t].name.as_str() == name)
            .map_or("0".into(), |token| format!("1 + {}", self.entry(*token)))
    }
}

/// How the scene looks at values of a type.
pub(crate) fn kind_of(program: &Program, ty: mosaic_ir::TyId) -> ValueKind {
    match program.types.get(ty) {
        Ty::Optional(of) => kind_of(program, *of),
        Ty::Bool => ValueKind::Bool,
        Ty::Int(_) => ValueKind::I32,
        Ty::Color => ValueKind::Color,
        Ty::Str => ValueKind::Str,
        Ty::Enum(id, _) => match program.enums[*id].name.as_str().rsplit('.').next() {
            Some("Extent") => ValueKind::Extent,
            Some("Paint") => ValueKind::Paint,
            Some("Motion") => ValueKind::Motion,
            Some("Tracks") => ValueKind::Tracks,
            _ => ValueKind::Enum,
        },
        Ty::Struct(id, _) => match program.structs[*id].name.as_str().rsplit('.').next() {
            Some("Font") => ValueKind::Font,
            Some("Shadow") => ValueKind::Shadow,
            Some("Transition") => ValueKind::Transition,
            Some("Motions") => ValueKind::Motion,
            Some("IconData") => ValueKind::Icon,
            _ => ValueKind::F32,
        },
        Ty::Refined(id) => kind_of(program, program.refined[*id].base),
        _ => ValueKind::F32,
    }
}

/// Whether the library looks into values of a type.
fn is_aggregate(program: &Program, ty: mosaic_ir::TyId) -> bool {
    matches!(program.types.get(ty), Ty::Struct(..) | Ty::Enum(..))
}

fn slot_count(style: &Style) -> usize {
    style.slots()
}

/// `MOS_P_GAP`
pub(crate) fn prop_name(prop: PropId) -> String {
    format!("MOS_P_{}", super::nodes::constant(prop))
}

/// Several things with commas between them, in lines that aren't too long.
pub(crate) fn wrapped(all: &[String]) -> String {
    let mut out = String::new();
    let mut column = 40;
    for (i, part) in all.iter().enumerate() {
        if i > 0 {
            out.push(',');
            if column + part.len() > 150 {
                out.push_str("\n  ");
                column = 2;
            } else {
                out.push(' ');
            }
        }
        out.push_str(part);
        column += part.len() + 2;
    }
    out
}

/// The parts of a condition, each before what it consists of.
fn cond(of: &Cond, out: &mut Vec<String>) {
    let widths = |w: &mosaic_ir::style::Widths| {
        format!(
            "{}, {}",
            float32(f64::from(w.from)),
            float32(f64::from(w.below))
        )
    };
    match of {
        Cond::Interaction(which) => out.push(format!(
            "{{MOS_WHEN_INTERACTION, {}, 0, 0}}",
            is_name(*which)
        )),
        Cond::Dark => out.push("{MOS_WHEN_DARK, 0, 0, 0}".into()),
        Cond::ReducedMotion => out.push("{MOS_WHEN_REDUCED_MOTION, 0, 0, 0}".into()),
        Cond::CanHover => out.push("{MOS_WHEN_CAN_HOVER, 0, 0, 0}".into()),
        Cond::SelfWidth(w) => out.push(format!("{{MOS_WHEN_SELF_WIDTH, 0, {}}}", widths(w))),
        Cond::WindowWidth(w) => out.push(format!("{{MOS_WHEN_WINDOW_WIDTH, 0, {}}}", widths(w))),
        Cond::Slot(slot) => out.push(format!("{{MOS_WHEN_SLOT, {slot}, 0, 0}}")),
        Cond::Not(of) => {
            out.push("{MOS_WHEN_NOT, 1, 0, 0}".into());
            cond(of, out);
        }
        Cond::All(parts) => {
            out.push(format!("{{MOS_WHEN_ALL, {}, 0, 0}}", parts.len()));
            parts.iter().for_each(|part| cond(part, out));
        }
        Cond::Any(parts) => {
            out.push(format!("{{MOS_WHEN_ANY, {}, 0, 0}}", parts.len()));
            parts.iter().for_each(|part| cond(part, out));
        }
    }
}

fn is_name(which: Interaction) -> String {
    format!("MOS_IS_{}", super::nodes::constant(which))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: usize = mosaic_abi::TEXT_SIZES.len();

    /// Looks as the runtime does.
    fn read(rows: &Rows, theme: usize, token: usize) -> Option<&str> {
        let (row, sized) = rows.places[theme]?;
        let [token, first_sized, sized] =
            [token, rows.first_sized, sized].map(|n| u16::try_from(n).expect("it is small"));
        Some(&rows.entries[row + mosaic_abi::token_at(token, first_sized, sized)])
    }

    /// Compares each token of each theme with the full table, and gives how many values are in the rows.
    fn right(themes: &[Option<Vec<String>>], sizes: usize) -> usize {
        let (order, rows) = Rows::new(themes, sizes);
        for (at, theme) in themes.iter().enumerate() {
            let Some(theme) = theme else {
                assert_eq!(rows.places[at], None);
                continue;
            };
            assert_eq!(order.len(), theme.len());
            for (number, token) in order.iter().enumerate() {
                let seen = read(&rows, at, number);
                assert_eq!(seen, Some(&*theme[*token]), "theme {at}, token {token}");
            }
        }
        let full: usize = themes.iter().flatten().map(Vec::len).sum();
        assert!(rows.entries.len() <= full);
        rows.entries.len()
    }

    /// Three themes, of which the program never shows the second one, in all sizes and both contrasts.
    fn themes(
        sizes: usize,
        of: impl Fn(usize, usize, usize) -> Vec<String>,
    ) -> Vec<Option<Vec<String>>> {
        let mut all = Vec::new();
        for contrast in 0..2 {
            for size in 0..sizes {
                all.extend((0..3).map(|theme| (theme != 1).then(|| of(theme, size, contrast))));
            }
        }
        all
    }

    #[test]
    fn every_token_of_every_theme_is_found() {
        // The font is between the colors, and each theme has another one.
        let usual = |theme: usize, size: usize, contrast: usize| {
            vec![
                format!("surface {theme}"),
                format!("font {theme} {size}"),
                format!("text {theme} {contrast}"),
                "gap".to_owned(),
            ]
        };
        // Three values for each theme and contrast, and one for each theme and size.
        assert_eq!(right(&themes(SIZES, usual), 3), 4 * 3 + 2 * SIZES);
        // Without sizes of text, what more contrast changes has rows of its own.
        assert_eq!(right(&themes(1, usual), 3), 2 * 3 + 4);
        // Nothing but the themes themselves.
        let small = &themes(1, usual)[..3];
        assert_eq!(right(small, 0), 2 * 4);
        assert_eq!(right(&[None, None], 0), 0);
    }

    #[test]
    fn what_cant_be_divided_is_not_larger_than_before() {
        let each = |theme: usize, size: usize, contrast: usize| {
            let of = |name: &str| format!("{name} {theme} {size} {contrast}");
            vec![of("a"), of("b")]
        };
        let all = themes(SIZES, each);
        assert_eq!(right(&all, 3), 2 * 2 * SIZES * 2);
        assert_eq!(Rows::new(&all, 3).1.first_sized, 0);
    }
}
