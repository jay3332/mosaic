//! Accents of fonts that don't say where to put them.
//!
//! San Francisco and New York have the common letters with their accents, and leave the rest to Core Text, which goes by
//! the shapes of the letter and of the accent. This does the same. The example `core_text` compares the results.

use super::Glyph;
use crate::{font::Font, paragraph::Char};

/// Where a mark goes.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Above,
    /// Above the right edge.
    AboveRight,
    /// Above this letter and the next one.
    AboveBoth,
    /// Touches the upper right corner.
    Horn,
    Below,
    BelowBoth,
    /// Touches the lower edge.
    Tail,
    Through,
}

/// Follows from the combining class of the character. None for those that aren't accents: vowel signs and others that
/// have a place in the font.
const fn side(c: char) -> Option<Side> {
    let side = match c as u32 {
        0x31B => Side::Horn,
        0x315 | 0x31A | 0x358 | 0x1DF6 => Side::AboveRight,
        0x35D..=0x35E | 0x360..=0x361 | 0x1DCD => Side::AboveBoth,
        0x35C | 0x35F | 0x362 | 0x1DFC => Side::BelowBoth,
        0x321..=0x322 | 0x327..=0x328 | 0x1DD0 => Side::Tail,
        0x334..=0x338
        | 0x488..=0x489
        | 0x1ABE
        | 0x20D2..=0x20D3
        | 0x20D8..=0x20DA
        | 0x20DD..=0x20E0
        | 0x20E2..=0x20E6
        | 0x20EA..=0x20EB => Side::Through,
        0x316..=0x319
        | 0x31C..=0x320
        | 0x323..=0x326
        | 0x329..=0x333
        | 0x339..=0x33C
        | 0x347..=0x349
        | 0x34D..=0x34E
        | 0x353..=0x356
        | 0x359..=0x35A
        | 0x1AB5..=0x1ABA
        | 0x1ABD
        | 0x1ABF..=0x1AC0
        | 0x1AC3..=0x1AC4
        | 0x1ACA
        | 0x1DC2
        | 0x1DCA
        | 0x1DCF
        | 0x1DF9
        | 0x1DFD
        | 0x1DFF
        | 0x20E8
        | 0x20EC..=0x20EF
        | 0xFE27..=0xFE2D => Side::Below,
        0x300..=0x36F
        | 0x483..=0x487
        | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF
        | 0x20D0..=0x20FF
        | 0xFE20..=0xFE2F => Side::Above,
        _ => return None,
    };
    Some(side)
}

/// Moves the marks among the glyphs of text that is read from the left. The clusters of the glyphs count from the start
/// of `chars`.
pub(super) fn place(font: &Font, size: f32, chars: &[Char], glyphs: &mut [Glyph]) {
    let mut rest = glyphs;
    while let Some(start) = rest.first() {
        let cluster = start.cluster;
        let count = rest.iter().take_while(|g| g.cluster == cluster).count();
        let (group, after) = rest.split_at_mut(count);
        rest = after;
        if let ([base, marks @ ..], Some(chars)) = (group, chars.get(cluster as usize + 1..))
            && !marks.is_empty()
        {
            around(font, size, base, marks, chars);
        }
    }
}

/// `chars` is the text after the first character of the cluster.
fn around(font: &Font, size: f32, base: &Glyph, marks: &mut [Glyph], chars: &[Char]) {
    let count = chars.iter().take_while(|c| !c.starts_cluster()).count();
    let (own, after) = chars.split_at(count);
    let extent = font.extent(base.id(), size);
    let shape = extent.unwrap_or_default();
    let (mut top, mut bottom) = (shape.top, shape.bottom);
    let metrics = font.metrics(size);
    let gap = metrics.x_height / 5.0;
    let middle = font.advance(base.id(), size) / 2.0;
    let mut pen = base.advance;
    for glyph in marks {
        let of = |c: &&Char| font.glyph(c.get()) == Some(glyph.id());
        let Some(side) = own.iter().find(of).and_then(|c| side(c.get())) else {
            // It is part of the letter.
            pen += glyph.advance;
            continue;
        };
        let Some(mark) = font.extent(glyph.id(), size) else {
            continue;
        };
        if matches!(side, Side::AboveBoth | Side::BelowBoth)
            && let Some(next) = after.first().and_then(|c| font.glyph(c.get()))
            && let Some(next) = font.extent(next, size)
        {
            (top, bottom) = (top.max(next.top), bottom.min(next.bottom));
        }
        // Tall letters leave less room to the line above.
        let gap_above = if top >= metrics.cap_height * 0.9999 {
            metrics.cap_height / 8.0
        } else {
            gap
        };
        let x = match side {
            Side::Above | Side::Below | Side::Tail => middle - mark.middle().0,
            Side::AboveRight | Side::Horn => shape.right - mark.right,
            Side::AboveBoth | Side::BelowBoth => base.advance - mark.middle().0,
            Side::Through => shape.middle().0 - mark.middle().0,
        };
        let y = match side {
            // Accents of a space, which stand for themselves.
            _ if extent.is_none() => 0.0,
            Side::Above | Side::AboveRight | Side::AboveBoth => top + gap_above - mark.bottom,
            Side::Below | Side::BelowBoth => bottom - gap - mark.top,
            Side::Horn => shape.top - mark.bottom,
            Side::Tail => bottom - mark.top,
            Side::Through => shape.middle().1 - mark.middle().1,
        };
        match side {
            Side::Above | Side::AboveRight | Side::AboveBoth => top = y + mark.top,
            Side::Below | Side::BelowBoth | Side::Tail => bottom = y + mark.bottom,
            Side::Horn | Side::Through => {}
        }
        // What is higher up is further to the right in slanted text.
        glyph.dx = x - pen + y * font.slant();
        glyph.dy = 0.0 - y;
        glyph.advance = 0.0;
    }
}
