//! Punctuation of Chinese and Japanese text. A bracket or a full stop there is as wide as an ideograph, and half of
//! that is empty. Between two such signs the empty halves add up to a hole, so one of them is left out.
//!
//! Which signs a text has, and what their glyphs look like at half the width, is found out once. Whether one of them
//! is half as wide depends on what is next to it on its line, so it is decided again for every line.

use super::Look;
use super::block::{Block, Char, Kind, Run, Shaped, glyphs_of};
use crate::{
    font::{FontDb, Ink},
    shape::Glyph,
};
use std::ops::Range;

/// What a sign does with those next to it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Role {
    /// Full-width, and empty on the side where reading starts.
    Open,
    /// Full-width, and empty on the side where reading ends.
    Close,
    /// Empty on both sides.
    Middle,
    /// Like the first two, but not full-width, so it never changes itself.
    NarrowOpen,
    NarrowClose,
}

/// A character that is a sign, and the only one of its cluster.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sign {
    /// Number of the character in the block.
    at: u32,
    role: Role,
    /// That of the text.
    size: f32,
    /// How much less it advances at half its width, and how far it moves to the left, in px. 0 if it can't do that.
    less: f32,
    left: f32,
}

/// The role of a character, as far as it doesn't depend on the font.
enum Known {
    Role(Role),
    /// A quotation mark, which is only full-width in some fonts.
    Quote(Role),
    /// It is on the left in some fonts and languages, and in the middle in others.
    Dot,
}

/// True for the signs that can get narrower.
#[inline]
pub(super) const fn is_wide(c: Char) -> bool {
    // Few characters that come often in other text are among these, so the rest can be slow.
    matches!(c.code(), 0x2018..=0x201D | 0x3001..=0x301F | 0xFF08..=0xFF60)
        && matches!(
            known(c.code()),
            Some(Known::Quote(_) | Known::Dot | Known::Role(Role::Open | Role::Close))
        )
}

const fn known(code: u32) -> Option<Known> {
    Some(match code {
        0x2018 | 0x201C => Known::Quote(Role::Open),
        0x2019 | 0x201D => Known::Quote(Role::Close),
        0x3008 | 0x300A | 0x300C | 0x300E | 0x3010 | 0x3014 | 0x3016 | 0x3018 | 0x301A | 0x301D
        | 0xFF08 | 0xFF3B | 0xFF5B | 0xFF5F => Known::Role(Role::Open),
        0x3009 | 0x300B | 0x300D | 0x300F | 0x3011 | 0x3015 | 0x3017 | 0x3019 | 0x301B | 0x301E
        | 0x301F | 0xFF09 | 0xFF3D | 0xFF5D | 0xFF60 => Known::Role(Role::Close),
        0x3001 | 0x3002 | 0xFF0C | 0xFF0E | 0xFF1A | 0xFF1B => Known::Dot,
        0xB7 | 0x2027 | 0x30FB | 0x3000 => Known::Role(Role::Middle),
        _ => return None,
    })
}

/// True if a sign is half as wide on a line with some of the characters of the block.
fn is_half(signs: &[Sign], n: usize, line: &Range<u32>) -> bool {
    let sign = signs[n];
    let next_to = |n: usize, at: Option<u32>| {
        let other = signs.get(n)?;
        (Some(other.at) == at && line.contains(&other.at)).then_some(other)
    };
    match sign.role {
        Role::Open => {
            next_to(n.wrapping_sub(1), sign.at.checked_sub(1)).is_some_and(|before| {
                match before.role {
                    Role::Open | Role::Middle | Role::NarrowOpen => true,
                    // One half is left out, and that is the smaller one.
                    Role::Close => before.size >= sign.size,
                    Role::NarrowClose => false,
                }
            })
        }
        Role::Close => next_to(n + 1, Some(sign.at + 1)).is_some_and(|after| match after.role {
            Role::Close | Role::Middle | Role::NarrowClose => true,
            Role::Open => after.size > sign.size,
            Role::NarrowOpen => false,
        }),
        Role::Middle | Role::NarrowOpen | Role::NarrowClose => false,
    }
}

/// Makes the signs of a run narrower that have to be, on a line with some of the characters of the block. `glyphs` are
/// those of `chars`. The sign at `last` is half as wide wherever it is.
pub(super) fn narrow(
    signs: &[Sign],
    glyphs: &mut [Glyph],
    rtl: bool,
    chars: &Range<u32>,
    line: &Range<u32>,
    last: Option<u32>,
) {
    let first = signs.partition_point(|s| s.at < chars.start);
    for (n, sign) in signs.iter().enumerate().skip(first) {
        if sign.at >= chars.end {
            break;
        }
        if sign.less > 0.0 && (last == Some(sign.at) || is_half(signs, n, line)) {
            let own = glyphs_of(glyphs, rtl, sign.at..sign.at + 1);
            if let [glyph] = &mut glyphs[own] {
                // Negative tracking may have left less than that.
                glyph.advance = (glyph.advance - sign.less).max(0.0);
                glyph.dx -= sign.left;
            }
        }
    }
}

/// How much narrower a line gets that ends with a character if that is a closing sign at half its width. None if it
/// already is, on a line with some of the characters of the block.
pub(super) fn at_end(signs: &[Sign], at: u32, line: &Range<u32>) -> Option<f32> {
    let n = signs.binary_search_by_key(&at, |s| s.at).ok()?;
    let sign = signs[n];
    let can = sign.role == Role::Close && sign.less > 0.0 && !is_half(signs, n, line);
    can.then_some(sign.less)
}

impl Block {
    /// Finds the signs of a text that was shaped, and makes those narrower that are next to each other.
    pub(super) fn find_signs(&self, db: &mut FontDb, looks: &[Look], shaped: &mut Shaped) {
        if db.as_cells().is_some() {
            return;
        }
        let mut signs = std::mem::take(&mut shaped.signs);
        for run in shaped.runs.iter().filter(|r| r.kind == Kind::Text) {
            for at in run.start..run.end {
                signs.extend(self.sign(db, looks, shaped, run, at));
            }
        }
        let line = 0..self.len();
        for run in &*shaped.runs {
            let glyphs = &mut shaped.glyphs[run.glyphs.0 as usize..run.glyphs.1 as usize];
            let chars = run.start..run.end;
            narrow(&signs, glyphs, run.rtl(), &chars, &line, None);
        }
        shaped.signs = signs;
    }

    fn sign(
        &self,
        db: &mut FontDb,
        looks: &[Look],
        shaped: &Shaped,
        run: &Run,
        at: u32,
    ) -> Option<Sign> {
        let c = self.chars[at as usize];
        let after = self.chars.get(at as usize + 1);
        if !c.starts_cluster() || after.is_some_and(|c| !c.starts_cluster()) {
            return None;
        }
        let size = looks[run.style as usize].text.size;
        let narrow = |role| Sign {
            at,
            role,
            size,
            less: 0.0,
            left: 0.0,
        };
        let known = match known(c.code()) {
            Some(Known::Role(Role::Middle)) => return Some(narrow(Role::Middle)),
            Some(known) => known,
            None => {
                let props = c.props();
                return if props.is_opening() {
                    Some(narrow(Role::NarrowOpen))
                } else {
                    props.is_closing().then(|| narrow(Role::NarrowClose))
                };
            }
        };
        let glyphs = &shaped.glyphs[run.glyphs.0 as usize..run.glyphs.1 as usize];
        let own = glyphs_of(glyphs, run.rtl(), at..at + 1);
        let (ink, half) = match &glyphs[own] {
            [glyph] if !glyph.is_hidden() => db.half(run.font, glyph.id()),
            _ => (Ink::Other, None),
        };
        let role = match (known, ink) {
            (Known::Role(role), _) => role,
            (Known::Quote(Role::Open), Ink::Right) => Role::Open,
            (Known::Quote(Role::Open), _) => return Some(narrow(Role::NarrowOpen)),
            (Known::Quote(_), Ink::Left) => Role::Close,
            (Known::Quote(_), _) => return Some(narrow(Role::NarrowClose)),
            (Known::Dot, Ink::Left) => Role::Close,
            (Known::Dot, Ink::Middle) => return Some(narrow(Role::Middle)),
            (Known::Dot, _) => return None,
        };
        Some(Sign {
            less: half.map_or(0.0, |h| h.less * size),
            left: half.map_or(0.0, |h| h.left * size),
            ..narrow(role)
        })
    }

    /// Marks the places where cutting the text makes a sign wider again.
    pub(super) fn join_signs(&mut self, signs: &[Sign]) {
        let line = 0..self.len();
        for (n, sign) in signs.iter().enumerate() {
            if sign.less > 0.0 && is_half(signs, n, &line) {
                let second = if sign.role == Role::Open {
                    sign.at
                } else {
                    sign.at + 1
                };
                self.chars[second as usize].join();
            }
        }
    }
}
