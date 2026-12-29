//! The letters and icons of a program, drawn before it runs: a chip has no fonts, only pictures of the letters that the program can show.
//!
//! They are drawn as the normal painter draws them, so that a picture of a device can be compared with one of `mosaic render`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use mosaic_abi::{NodeKind, PropId};
use mosaic_base::{Diagnostic, Span};
use mosaic_ir::visit::read::{self, Visitor};
use mosaic_ir::{
    Attr, BlockId, CellId, CellKind, CompId, CompUse, Const, Expr, ExprKind, Node, Program,
    StructId, ThemeId, TokenId, Ty,
};
use mosaic_paint::{
    Affine, Cap, Color, FillRule, GlyphMask, GlyphRasterizer, Join, Painter, Path, Pixmap, Point,
    Renderer, Stroke,
};
use mosaic_text::{FontDb, OutlineSink, Paragraph, TextStyle};

use crate::fonts::Shown;

/// The most fonts that `device/scene.c` can tell apart.
const MOST_FONTS: usize = 64;

/// How large letters can be: `device/assets.h` has a byte for each side of one.
const LARGEST: f64 = 96.0;

/// What a program shows, as C for `device/assets.h`.
pub(super) struct Assets {
    pub text: String,
    /// What isn't as good as it could be.
    pub notes: Vec<String>,
}

/// A font of the program. Sizes are in 1/64 px.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Font {
    size: u16,
    weight: u16,
    italic: bool,
    tabular: bool,
    family: String,
}

/// An icon, with its numbers in 1/1000.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct Icon {
    path: String,
    side: u32,
    stroke: u32,
    is_even_odd: bool,
}

/// Draws all that a program after `mono` and `opt` can show.
///
/// # Errors
/// When letters are too large, or too many. The place is that of the font.
pub(super) fn assets(program: &Program, mut db: FontDb) -> Result<Assets, Vec<Diagnostic>> {
    let mut look = Look::new(program);
    look.all();
    let mut notes = Vec::new();
    let mut problems = Vec::new();
    for (font, span) in &look.fonts {
        if f64::from(font.size) > LARGEST * 64.0 {
            let size = f64::from(font.size) / 64.0;
            let message = format!(
                "a device can't do this: letters of {size}px, and the largest are {LARGEST}px"
            );
            problems.push(Diagnostic::error("program.unsupported", *span, message));
        }
    }
    if look.fonts.len() > MOST_FONTS {
        let span = look.fonts.values().next().copied().unwrap_or_default();
        let message = format!(
            "a device can't do this: {} sizes and weights of text, and the most are {MOST_FONTS}",
            look.fonts.len()
        );
        problems.push(Diagnostic::error("program.unsupported", span, message));
    }
    if !problems.is_empty() {
        return Err(problems);
    }
    if look.has_unknown_font {
        notes.push("A size of text is worked out while the program runs. The nearest one is shown that is written in the program or its theme.".to_owned());
    }
    let shown = Shown::of(program);
    let mut letters: BTreeSet<char> = shown.letters.iter().collect();
    if let Some(why) = &shown.others {
        letters.extend(' '..='~');
        notes.push(format!(
            "There are only letters of texts in the program and of ASCII, though {why}. A box stands for any other."
        ));
    }
    // What `overflow: .ellipsis` ends with.
    letters.insert('…');
    letters.retain(|c| !c.is_control() && u32::from(*c) <= 0xFFFF);

    let mut pen = Pen::new();
    let mut out = String::from(
        "// The letters and icons of the program, drawn by `mosaic build`.\n#include \"assets.h\"\n\n",
    );
    let (mut fonts, mut icons) = (String::new(), String::new());
    let mut unknown = BTreeSet::new();
    let mut count = 0;
    for (font, span) in &look.fonts {
        let drawn = pen.font(&mut db, font, &letters, &mut unknown);
        if drawn.bits.len() > 4 << 16 {
            let kilobytes = drawn.bits.len() / 1024;
            let message = format!(
                "a device can't do this: the letters of this font take {kilobytes} kB, and the most are 256 kB"
            );
            return Err(vec![Diagnostic::error(
                "program.unsupported",
                *span,
                message,
            )]);
        }
        numbers(
            &mut out,
            &format!("uint16_t font_{count}_codes"),
            drawn.glyphs.iter().map(|g| g.code.to_string()),
        );
        numbers(
            &mut out,
            &format!("mcu_glyph font_{count}_glyphs"),
            drawn.glyphs.iter().map(|g| {
                format!(
                    "{{{}, {}, {}, {}, {}, {}}}",
                    g.at, g.advance, g.x, g.y, g.width, g.height
                )
            }),
        );
        numbers(
            &mut out,
            &format!("uint8_t font_{count}_bits"),
            drawn.bits.iter().map(u8::to_string),
        );
        let _ = writeln!(
            fonts,
            "  {{{}, {}, {}, mcu_style({}, {}, {}u), {}, {}, font_{count}_codes, font_{count}_glyphs, font_{count}_bits}}, // {}px",
            font.size,
            font.weight,
            drawn.glyphs.len(),
            u8::from(font.italic),
            u8::from(font.tabular),
            hash(&font.family),
            drawn.ascent,
            drawn.descent,
            f64::from(font.size) / 64.0,
        );
        count += 1;
    }
    // Such as a soft hyphen, which nobody sees anyway.
    unknown.retain(|c| {
        !matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
    });
    if !unknown.is_empty() {
        let some: String = unknown.iter().take(8).collect();
        notes.push(format!("No font has these letters: `{some}`."));
    }
    let mut number = 0;
    for icon in &look.icons {
        for size in &look.sizes {
            let Some(bits) = pen.icon(icon, *size) else {
                continue;
            };
            numbers(
                &mut out,
                &format!("uint8_t icon_{number}"),
                bits.iter().map(u8::to_string),
            );
            let _ = writeln!(icons, "  {{{}u, {size}, icon_{number}}},", hash(&icon.path));
            number += 1;
        }
    }
    numbers(
        &mut out,
        "uint8_t mcu_corners",
        corners().iter().map(u8::to_string),
    );
    // C has no empty lists.
    if fonts.is_empty() {
        fonts.push_str("  {0},\n");
    }
    if icons.is_empty() {
        icons.push_str("  {0},\n");
    }
    let _ = write!(
        out,
        "const mcu_font mcu_fonts[] = {{\n{fonts}}};\nconst mcu_icon mcu_icons[] = {{\n{icons}}};\n\
         const uint16_t mcu_font_count = {count}, mcu_icon_count = {number};\n"
    );
    // Everybody but these three belongs to this file alone.
    let out = out.replace(
        "static const uint8_t mcu_corners",
        "const uint8_t mcu_corners",
    );
    Ok(Assets { text: out, notes })
}

/// `mcu_hash` of `device/scene.c`.
fn hash(text: &str) -> u32 {
    let step = |h: u32, b: u8| (h ^ u32::from(b)).wrapping_mul(16_777_619);
    text.bytes().fold(2_166_136_261, step)
}

/// A constant list.
fn numbers(out: &mut String, name: &str, all: impl Iterator<Item = String>) {
    let _ = writeln!(out, "static const {name}[] = {{");
    let mut line = String::from(" ");
    let mut is_empty = true;
    for number in all {
        is_empty = false;
        if line.len() + number.len() > 148 {
            let _ = writeln!(out, "{line}");
            line = String::from(" ");
        }
        let _ = write!(line, " {number},");
    }
    if is_empty {
        line.push_str(" 0,");
    }
    let _ = writeln!(out, "{line}\n}};");
}

/// How far each line of a corner is from the side, as `device/assets.h` says.
fn corners() -> Vec<u8> {
    let mut all = Vec::new();
    for radius in 1..=16_i32 {
        for y in 0..radius {
            for i in 0..4 {
                let down = 8 * (radius - y) - 2 * i - 1;
                let across = f64::from(64 * radius * radius - down * down).sqrt();
                all.push((16 * radius - (2.0 * across) as i32) as u8);
            }
        }
    }
    all
}

// Drawing ------------------------------------------------------------------------------------------------------------

struct Glyph {
    code: u32,
    at: usize,
    advance: i32,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

struct Drawn {
    glyphs: Vec<Glyph>,
    bits: Vec<u8>,
    ascent: i32,
    descent: i32,
}

struct Pen {
    raster: GlyphRasterizer,
    renderer: Renderer,
    path: Path,
}

struct Outline<'a>(&'a mut Path);

impl OutlineSink for Outline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(Point::new(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(Point::new(x, y));
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.0.quad_to(Point::new(cx, cy), Point::new(x, y));
    }
    fn cubic_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b) = (Point::new(ax, ay), Point::new(bx, by));
        self.0.cubic_to(a, b, Point::new(x, y));
    }
    fn close(&mut self) {
        self.0.close();
    }
}

/// 4 bits for each pixel, each row from a new byte on.
fn pack(mask: &GlyphMask, bits: &mut Vec<u8>) {
    let four = |alpha: u8| ((u32::from(alpha) * 15 + 127) / 255) as u8;
    for y in 0..mask.bounds().height() as u32 {
        for pair in mask.row(y).chunks(2) {
            bits.push(four(pair[0]) << 4 | pair.get(1).map_or(0, |alpha| four(*alpha)));
        }
    }
}

/// How far the pen goes on after a letter. Spaces have a width only between others.
fn width(db: &mut FontDb, c: char, style: TextStyle) -> f32 {
    let mut of = |text: &str| Paragraph::plain(text, style).natural_width(db);
    if c.is_whitespace() {
        of(&format!("|{c}|")) - of("|") * 2.0
    } else {
        of(c.encode_utf8(&mut [0; 4]))
    }
}

fn fixed(px: f32) -> i32 {
    (px * 64.0).round() as i32
}

impl Pen {
    fn new() -> Self {
        Self {
            raster: GlyphRasterizer::new(),
            renderer: Renderer::new(),
            path: Path::new(),
        }
    }

    /// The letters of a font. The first one is the box for what isn't there.
    fn font(
        &mut self,
        db: &mut FontDb,
        font: &Font,
        letters: &BTreeSet<char>,
        unknown: &mut BTreeSet<char>,
    ) -> Drawn {
        let size = f32::from(font.size) / 64.0;
        let style = TextStyle {
            family: db.family(&font.family),
            size,
            line: size,
            weight: font.weight,
            italic: font.italic,
            tabular: font.tabular,
            ..TextStyle::default()
        };
        let id = db.find(&style);
        let metrics = db.font(id).metrics(size);
        let mut drawn = Drawn {
            glyphs: Vec::new(),
            bits: Vec::new(),
            ascent: fixed(metrics.ascent),
            descent: fixed(metrics.descent),
        };
        self.path.clear();
        for (inset, is_inner) in [(0.0, false), (1.0, true)] {
            let (right, top) = ((size * 0.5).round() - inset, -(size * 0.7).round() + inset);
            let mut around = [(inset, -inset), (right, -inset), (right, top), (inset, top)];
            if is_inner {
                around.reverse();
            }
            self.path.move_to(Point::new(around[0].0, around[0].1));
            for (x, y) in &around[1..] {
                self.path.line_to(Point::new(*x, *y));
            }
            self.path.close();
        }
        self.glyph(&mut drawn, 0, size * 0.6);
        for c in letters {
            let mut buffer = [0; 4];
            let mut one = Paragraph::plain(c.encode_utf8(&mut buffer), style);
            one.layout(db, f32::INFINITY);
            self.path.clear();
            let mut is_there = c.is_whitespace();
            for run in one.runs(0) {
                for glyph in run.glyphs() {
                    // One with pictures in its font has no outline.
                    db.font(run.font)
                        .outline(glyph.id, run.size, &mut Outline(&mut self.path));
                    is_there |= glyph.id != 0;
                }
            }
            if is_there {
                let advance = width(db, *c, style);
                self.glyph(&mut drawn, u32::from(*c), advance);
            } else {
                unknown.insert(*c);
            }
        }
        drawn
    }

    /// Adds what is in the path.
    fn glyph(&mut self, drawn: &mut Drawn, code: u32, advance: f32) {
        let mask = self
            .raster
            .mask(&self.path, &Affine::IDENTITY, FillRule::NonZero);
        let area = mask.bounds();
        drawn.bits.resize(drawn.bits.len().next_multiple_of(4), 0);
        drawn.glyphs.push(Glyph {
            code,
            at: drawn.bits.len() / 4,
            advance: fixed(advance),
            x: area.left,
            y: area.top,
            width: area.width() as u32,
            height: area.height() as u32,
        });
        pack(&mask, &mut drawn.bits);
    }

    /// An icon in a square with sides of `size` pixels.
    fn icon(&mut self, icon: &Icon, size: u32) -> Option<Vec<u8>> {
        let path = Path::from_svg(&icon.path)?;
        let scale = size as f32 * 1000.0 / icon.side as f32;
        let mut pixmap = Pixmap::new(size, size);
        let bounds = pixmap.bounds();
        let mut canvas = self.renderer.paint(&mut pixmap, bounds);
        canvas.transform(&Affine::scale(scale, scale));
        if icon.stroke > 0 {
            let stroke = Stroke {
                cap: Cap::Round,
                join: Join::Round,
                ..Stroke::new(icon.stroke as f32 / 1000.0)
            };
            canvas.stroke_path(&path, &stroke, &Color::WHITE.into());
        } else {
            let rule = match icon.is_even_odd {
                true => FillRule::EvenOdd,
                false => FillRule::NonZero,
            };
            canvas.fill_path(&path, rule, &Color::WHITE.into());
        }
        drop(canvas);
        let alpha: Vec<u8> = pixmap.pixels().iter().map(|p| (p >> 24) as u8).collect();
        let mut bits = Vec::new();
        pack(&GlyphMask::new(0, 0, size, size, &alpha)?, &mut bits);
        Some(bits)
    }
}

// Finding ------------------------------------------------------------------------------------------------------------

/// Values, each with the component around it.
type Values = Vec<(Expr, Option<CompId>)>;

/// Finds the fonts and icons that are written in a program.
struct Look<'p> {
    program: &'p Program,
    theme: Option<ThemeId>,
    font: Option<StructId>,
    icon: Option<StructId>,
    comp: Option<CompId>,
    fonts: BTreeMap<Font, Span>,
    has_unknown_font: bool,
    icons: BTreeSet<Icon>,
    /// How large icons are, in px.
    sizes: BTreeSet<u32>,
    /// Widths of icons.
    widths: Values,
    /// What components get for their properties.
    given: BTreeMap<(CompId, CellId), Values>,
}

impl<'p> Look<'p> {
    fn new(program: &'p Program) -> Self {
        let find = |name: &str| {
            let mut all = program.lang.structs.iter();
            all.find(|(own, _)| *own == name).map(|(_, id)| *id)
        };
        Self {
            program,
            theme: program.app.as_ref().map(|app| app.theme),
            font: find("Font"),
            icon: find("IconData"),
            comp: None,
            fonts: BTreeMap::new(),
            has_unknown_font: false,
            icons: BTreeSet::new(),
            sizes: BTreeSet::new(),
            widths: Vec::new(),
            given: BTreeMap::new(),
        }
    }

    fn all(&mut self) {
        let program = self.program;
        for (id, comp) in program.comps.iter_enumerated() {
            self.comp = Some(id);
            read::walk_component(self, comp);
        }
        self.comp = None;
        for func in &program.funcs {
            read::walk_func(self, func);
        }
        for global in &program.globals {
            self.code(&global.value);
        }
        for value in program.tokens.iter().filter_map(|t| t.derived.as_ref()) {
            self.expr(value);
        }
        // A device has only one theme, and others may have other fonts.
        if let Some(theme) = self.theme {
            for value in &program.themes[theme].values {
                self.expr(value);
            }
        }
        for (value, comp) in std::mem::take(&mut self.widths) {
            self.width(&value, comp, 0);
        }
        if self.sizes.is_empty() && !self.icons.is_empty() {
            self.sizes.insert(16);
        }
    }

    /// The parts of a value that is known, also where it is a token.
    fn parts<'a>(&'a self, value: &'a Expr) -> Option<&'a [Expr]> {
        match &value.kind {
            ExprKind::Struct(parts) => Some(parts),
            ExprKind::Token(token) => self.parts(self.token(*token)?),
            ExprKind::Global(global) => self.parts(&self.program.globals[*global].value.expr),
            _ => None,
        }
    }

    fn token(&self, token: TokenId) -> Option<&Expr> {
        let program = self.program;
        let own = &program.tokens[token];
        own.derived
            .as_ref()
            .or_else(|| program.themes[self.theme?].values.get(token))
    }

    fn known<'a>(&'a self, value: &'a Expr) -> Option<&'a Const> {
        match &value.kind {
            ExprKind::Const(value) => Some(value),
            ExprKind::Convert(_, inner) => self.known(inner),
            ExprKind::Token(token) => self.known(self.token(*token)?),
            ExprKind::Global(global) => self.known(&self.program.globals[*global].value.expr),
            ExprKind::Field(of, at) => self.known(self.parts(of)?.get(*at as usize)?),
            _ => None,
        }
    }

    fn number(&self, value: &Expr) -> Option<f64> {
        match self.known(value)? {
            Const::Float(x) => Some(*x),
            Const::Int(x) => Some(*x as f64),
            _ => None,
        }
    }

    fn text(&self, value: &Expr) -> Option<String> {
        match self.known(value)? {
            Const::Str(text) => Some(text.to_string()),
            _ => None,
        }
    }

    fn part<'a>(&self, of: StructId, parts: &'a [Expr], name: &str) -> Option<&'a Expr> {
        let mut fields = self.program.structs[of].fields.iter();
        parts.get(fields.position(|field| field.name == name)?)
    }

    fn font_of(&self, id: StructId, parts: &[Expr]) -> Option<Font> {
        let part = |name: &str| self.part(id, parts, name);
        let is = |name: &str| match self.known(part(name)?)? {
            Const::Bool(is) => Some(*is),
            _ => None,
        };
        Some(Font {
            size: (self.number(part("size")?)? * 64.0).round() as u16,
            weight: self.number(part("weight")?)? as u16,
            italic: is("italic")?,
            tabular: is("tabular")?,
            family: self.text(part("family")?)?,
        })
    }

    fn icon_of(&self, id: StructId, parts: &[Expr]) -> Option<Icon> {
        let part = |name: &str| self.part(id, parts, name);
        let thousand = |name: &str| Some((self.number(part(name)?)? * 1000.0).round() as u32);
        Some(Icon {
            path: self.text(part("path")?)?,
            side: thousand("size")?,
            stroke: thousand("stroke")?,
            is_even_odd: matches!(&part("fill_rule")?.kind, ExprKind::Variant(1, _)),
        })
    }

    /// Follows the width of an icon to numbers.
    fn width(&mut self, value: &Expr, comp: Option<CompId>, depth: u32) {
        if depth > 8 {
            return;
        }
        if let Some(px) = self.number(value) {
            if (1.0..=128.0).contains(&px) {
                self.sizes.insert(px.round() as u32);
            }
            return;
        }
        match &value.kind {
            ExprKind::Variant(_, parts) => {
                for part in parts {
                    self.width(part, comp, depth + 1);
                }
            }
            ExprKind::Some(inner) | ExprKind::Convert(_, inner) => {
                self.width(inner, comp, depth + 1);
            }
            ExprKind::If(_, then, or_else) => {
                self.width(then, comp, depth + 1);
                if let Some(or_else) = or_else {
                    self.width(or_else, comp, depth + 1);
                }
            }
            ExprKind::Match(_, arms) => {
                for arm in arms {
                    self.width(&arm.body, comp, depth + 1);
                }
            }
            ExprKind::Cell(cell) => {
                let Some(id) = comp else { return };
                let given = self.given.get(&(id, *cell)).cloned().unwrap_or_default();
                for (value, comp) in given {
                    self.width(&value, comp, depth + 1);
                }
                let program = self.program;
                if let CellKind::Computed(code) | CellKind::Let(code) =
                    &program.comps[id].cells[*cell].kind
                {
                    self.width(&code.expr, comp, depth + 1);
                }
            }
            _ => {}
        }
    }
}

impl Visitor for Look<'_> {
    fn expr(&mut self, e: &Expr) {
        if let (ExprKind::Struct(parts), Ty::Struct(id, _)) =
            (&e.kind, self.program.types.get(e.ty))
        {
            if Some(*id) == self.font {
                match self.font_of(*id, parts) {
                    Some(font) => {
                        self.fonts.entry(font).or_insert(e.span);
                    }
                    None => self.has_unknown_font = true,
                }
            } else if Some(*id) == self.icon {
                self.icons.extend(self.icon_of(*id, parts));
            }
        }
        read::walk_expr(self, e);
    }

    fn node(&mut self, block: BlockId, node: &Node) {
        if node.kind == NodeKind::Icon {
            let widths = node.attrs.iter().filter(|a| a.prop == PropId::Width);
            self.widths
                .extend(widths.map(|a: &Attr| (a.value.expr.clone(), self.comp)));
        }
        read::walk_node(self, block, node);
    }

    fn comp_use(&mut self, usage: &CompUse) {
        for (cell, value) in &usage.props {
            let given = self.given.entry((usage.comp, *cell)).or_default();
            given.push((value.expr.clone(), self.comp));
        }
        read::walk_comp_use(self, usage);
    }
}
