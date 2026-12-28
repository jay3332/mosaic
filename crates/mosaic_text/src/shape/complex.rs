//! Shaping with every rule a font has: ligatures, contextual forms, marks, reordering.
//!
//! Text is made of the same words over and over, so words are kept once they are shaped. That is only right if a word
//! looks the same in every text. Fonts may have rules that reach across spaces, for kerning with the space or for
//! forms that depend on the next word. The shaper tells how far it looked while it applied them: a word is shaped
//! with two spaces next to it, and if nothing looked at the outer one, nothing further away can matter. If something
//! did, the word is shaped together with the one next to it, and in the last resort the whole run is shaped at once.
//!
//! Most text doesn't even need that. Where a font's rules only kern, glyphs are put next to each other; see
//! [`Letters`].

use super::{
    Glyph, Request,
    letters::Letters,
    marks,
    pairs::Pairs,
    track,
    words::{CUT, Key, LONGEST, OPEN_LEFT, OPEN_RIGHT, Place, Words},
};
use crate::{
    font::{Font, FontId, Spacing},
    paragraph::Char,
};
use harfrust::{
    Buffer, BufferFlags, ClusterLevel, Direction, Feature, FontFuncs, GlyphId, GlyphInfo,
    GlyphPosition, Language, ShapeOptions, ShapePlan, ShaperFont, Tag, shape,
};
use std::{cell::Cell, ops::Range, str::FromStr};

const TABULAR: u8 = 1;
const NO_LIGATURES: u8 = 2;
const RTL: u8 = 4;
const NO_CONTEXT: u8 = 8;

/// Stands for characters that aren't drawn. No font has as many glyphs.
const INVISIBLE: u32 = 0xFF_FFFF;

/// Bytes for what is known about text, unless an app says otherwise.
const MEMORY: usize = 256 << 10;

/// A font at a size, with its rules for a script, a direction and a set of features.
struct Voice {
    key: u64,
    /// Number of its plan.
    plan: usize,
    /// What a space becomes, once it is known. None if the rules for it look at what is next to it, so that no word
    /// stands alone.
    space: Option<Option<Glyph>>,
    /// Those of ASCII characters, or none if there is no character that only kerning changes.
    letters: Box<[Letter]>,
}

/// The glyph of a character that only kerning changes, and its advance.
#[derive(Clone, Copy, Default)]
struct Letter {
    /// 0 as long as it isn't known.
    glyph: u32,
    advance: f32,
    /// Has a bit for each character that changes nothing when it comes next. The others that are known are in
    /// [`Pairs`].
    alone: [u64; 2],
}

impl Letter {
    /// Only right for ASCII characters.
    const fn is_alone(&self, next: u32) -> bool {
        self.alone[(next >> 6 & 1) as usize] >> (next & 63) & 1 != 0
    }
}

/// Which lookups of a font apply to a script, a direction and a set of features.
struct Plan {
    /// The part of a voice's key without the size.
    key: u32,
    plan: ShapePlan,
    /// Number of what is known about the letters of its font, if those may need no more than kerning.
    letters: Option<usize>,
}

/// Keeps what is expensive to make.
pub(crate) struct Shaper {
    buffer: Buffer,
    plans: Vec<Plan>,
    letters: Vec<(FontId, Letters)>,
    voices: Vec<Voice>,
    /// Most voices that are kept.
    most: usize,
    words: Words,
    pairs: Pairs,
    advances: Advances,
    locale: Box<str>,
    language: Option<Language>,
    /// Doesn't use what is known about parts of a run.
    #[cfg(test)]
    pub at_once: bool,
    // Memory that is used again.
    codes: Vec<u32>,
    glyphs: Vec<Glyph>,
}

impl Default for Shaper {
    fn default() -> Self {
        let mut out = Self {
            buffer: Buffer::new(),
            plans: Vec::new(),
            letters: Vec::new(),
            voices: Vec::new(),
            most: 0,
            words: Words::new(0),
            pairs: Pairs::new(0),
            advances: Advances::default(),
            locale: "".into(),
            language: None,
            #[cfg(test)]
            at_once: false,
            codes: Vec::new(),
            glyphs: Vec::new(),
        };
        out.set_limit(MEMORY);
        out
    }
}

impl Shaper {
    /// Limits the memory for what is known about text, and empties it.
    pub fn set_limit(&mut self, bytes: usize) {
        self.forget();
        self.words = Words::new(bytes / 2);
        self.pairs = Pairs::new(bytes / 8);
        self.most = (bytes / 8 * 3 / (128 * size_of::<Letter>())).clamp(4, 256);
    }

    /// Adds the glyphs of a run to `out`, from left to right. Returns true if there is one for each character, in the
    /// same order.
    pub fn shape(&mut self, request: &Request<'_>, out: &mut Vec<Glyph>) -> bool {
        let first = out.len();
        let (size, rtl) = (request.style.size, request.rtl);
        if request.font.model().is_none() {
            for i in request.range.clone() {
                out.push(Glyph::new(0, i as u32, size * 0.6));
            }
            if rtl {
                out[first..].reverse();
            }
            track(&mut out[first..], request.tracking(), rtl);
            return false;
        }
        if *self.locale != *request.locale {
            self.locale = request.locale.into();
            self.language = Language::from_str(request.locale).ok();
            self.plans.clear();
            self.forget();
        }
        let voice = self.voice(request);
        #[cfg(test)]
        if self.at_once {
            self.whole(request, voice, out);
            track(&mut out[first..], request.tracking(), rtl);
            return false;
        }
        let simple = self.letters(request, voice, out);
        if !simple {
            out.truncate(first);
            if !stands_alone(request) || !self.pieces(request, voice, out) {
                out.truncate(first);
                self.whole(request, voice, out);
            }
        }
        let tracking = request.tracking();
        if tracking != 0.0 {
            track(&mut out[first..], tracking, rtl);
        }
        simple
    }

    fn forget(&mut self) {
        self.voices.clear();
        self.words.clear();
        self.pairs.clear();
        self.advances = Advances::default();
    }

    /// Number of the voice of a run.
    fn voice(&mut self, request: &Request<'_>) -> usize {
        let mut set = 0;
        if request.style.tabular {
            set |= TABULAR;
        }
        // Letters that are spaced out can't be joined, as in CSS.
        if request.tracking() != 0.0 {
            set |= NO_LIGATURES;
        }
        // Fonts for code join signs with rules that look at what is around, so these are off too, as in CSS.
        if !request.style.ligatures {
            set |= NO_LIGATURES | NO_CONTEXT;
        }
        if request.rtl {
            set |= RTL;
        }
        let rules =
            u32::from(request.id.0) << 16 | u32::from(request.script.index()) << 8 | u32::from(set);
        let key = u64::from(request.style.size.to_bits()) << 32 | u64::from(rules);
        if let Some(n) = self.voices.iter().position(|v| v.key == key) {
            return n;
        }

        // An app has a few text styles. This many only come from sizes that are animated.
        if self.voices.len() >= self.most {
            self.forget();
        }
        let plan = match self.plans.iter().position(|p| p.key == rules) {
            Some(n) => n,
            None => {
                if let Some(model) = request.font.model() {
                    let (features, count) = features(set);
                    let plan = ShapePlan::new(
                        model,
                        direction(request.rtl),
                        script(request),
                        self.language.as_ref(),
                        &features[..count],
                    );
                    let simple = !request.rtl && matches!(&request.script.tag(), b"Latn" | b"Zyyy");
                    let letters = simple.then(|| {
                        let known = self.letters.iter().position(|l| l.0 == request.id);
                        known.unwrap_or_else(|| {
                            self.letters.push((request.id, Letters::of(model)));
                            self.letters.len() - 1
                        })
                    });
                    let script = request.script.tag();
                    let letters = letters.filter(|n| self.letters[*n].1.hold_for(script));
                    self.plans.push(Plan {
                        key: rules,
                        plan,
                        letters,
                    });
                }
                self.plans.len() - 1
            }
        };
        let letters = self.plans[plan].letters.map(|n| &self.letters[n].1);
        let count = if letters.is_some_and(|l| l.plain != 0) {
            128
        } else {
            0
        };
        self.voices.push(Voice {
            key,
            plan,
            space: None,
            letters: vec![Letter::default(); count].into(),
        });
        self.voices.len() - 1
    }

    /// Puts a run together from glyphs next to each other. Returns false if it has characters that need more than
    /// kerning.
    fn letters(&mut self, request: &Request<'_>, voice: usize, out: &mut Vec<Glyph>) -> bool {
        let first = out.len();
        let Some(new) = self.put_letters(request, voice, out) else {
            return true;
        };
        let chars = &request.chars[request.range.clone()];
        let Some(rules) = self.plans[self.voices[voice].plan].letters else {
            return false;
        };
        let rules = &self.letters[rules].1;
        let has = |set: u128, code: u32| code < 128 && set >> code & 1 != 0;
        let next = |n: usize| chars.get(n + 1).map(|c| c.first_code());
        if !chars.iter().enumerate().all(|(n, c)| {
            has(rules.plain, c.first_code())
                && next(n).is_none_or(|next| !has(rules.apart[c.code() as usize], next))
        }) {
            return false;
        }

        // Shape the part with everything that is new.
        let (known, pairs) = (&self.voices[voice].letters, &self.pairs);
        let is_new = |n: &usize| {
            let code = chars[*n].code();
            let letter = &known[code as usize];
            let paired = next(*n).filter(|next| !letter.is_alone(*next));
            letter.glyph == 0 || paired.is_some_and(|next| pairs.find(voice, code, next).is_none())
        };
        let last = (new..chars.len()).rev().find(is_new).unwrap_or(new);
        let chars = &chars[new..chars.len().min(last + 2)];
        let start = request.range.start + new;
        let part = Request {
            range: start..start + chars.len(),
            ..*request
        };
        let paired = rules.paired;
        out.truncate(first);
        self.whole(&part, voice, out);
        debug_assert_eq!(out.len() - first, chars.len(), "a rule that wasn't seen");
        let scale = Scale::new(request.style.size);
        let widths = Widths::new(&self.advances, request.font, request.style.size);
        for (n, glyph) in out[first..].iter().enumerate() {
            let code = chars[n].code();
            let letter = &mut self.voices[voice].letters[code as usize];
            letter.glyph = glyph.id();
            letter.advance = glyph.advance;
            if !has(paired, code) {
                letter.alone = [u64::MAX; 2];
            } else if let Some(next) = chars.get(n + 1).map(|c| c.code()) {
                let joined = out[first + n + 1].is_unsafe();
                letter.advance = scale.advance(widths.get(request, glyph.id()));
                if letter.advance == glyph.advance && !joined {
                    letter.alone[(next >> 6) as usize] |= 1 << (next & 63);
                } else {
                    self.pairs.add(voice, code, next, glyph.advance, joined);
                }
            }
        }
        out.truncate(first);
        // More pairs than there is memory for are left to the shaper.
        self.put_letters(request, voice, out).is_none()
    }

    /// Puts glyphs next to each other. Returns the place of the first one that isn't known, by itself or with the one
    /// after it.
    fn put_letters(
        &self,
        request: &Request<'_>,
        voice: usize,
        out: &mut Vec<Glyph>,
    ) -> Option<usize> {
        let first = out.len();
        out.extend((request.range.start as u32..request.range.end as u32).map(Glyph::hidden));
        let known = &*self.voices[voice].letters;
        let mut chars = request.chars[request.range.clone()].iter();
        let (last, glyphs) = out[first..].split_last_mut()?;
        // The character, and whether the text can't be cut before it.
        let mut code = chars.next()?.first_code();
        let mut joined = 0;
        for (n, (glyph, next)) in glyphs.iter_mut().zip(chars).enumerate() {
            let Some(letter) = known.get(code as usize) else {
                return Some(n);
            };
            let next = next.first_code();
            glyph.bits = letter.glyph | joined;
            (glyph.advance, joined) = (letter.advance, 0);
            if !letter.is_alone(next) {
                (glyph.advance, joined) = match self.pairs.find(voice, code, next) {
                    Some(pair) if letter.glyph != 0 => pair,
                    _ => return Some(n),
                };
            }
            code = next;
        }
        let letter = known.get(code as usize).filter(|l| l.glyph != 0);
        let Some(letter) = letter else {
            return Some(glyphs.len());
        };
        last.bits = letter.glyph | joined;
        last.advance = letter.advance;
        None
    }

    /// What a space becomes if nothing around it matters.
    fn space(&mut self, request: &Request<'_>, voice: usize) -> Option<Glyph> {
        if let Some(space) = self.voices[voice].space {
            return space;
        }
        let mut space = None;
        self.start(request);
        self.buffer.set_direction(Direction::Invalid);
        self.buffer.guess_segment_properties();
        // A script that is read from the right may go the other way. Which way it is shaped then depends on whether
        // there are only digits in the whole run.
        if request.rtl || self.buffer.direction() != Direction::RightToLeft {
            self.start(request);
            self.buffer.push(0x20, 0);
            self.run(request, voice);
            if let ([info], [position]) = (self.buffer.glyph_infos(), self.buffer.glyph_positions())
                && !info.unsafe_to_concat()
            {
                let scale = Scale::new(request.style.size);
                space = Some(scale.glyph(info, position));
            }
        }
        self.voices[voice].space = Some(space);
        space
    }

    /// Empties the buffer and says how it has to be shaped.
    fn start(&mut self, request: &Request<'_>) {
        let buffer = &mut self.buffer;
        buffer.clear();
        // Otherwise, a font without a space loses them, and their place in the text goes to a neighbor.
        buffer.set_invisible_glyph(Some(GlyphId::new(INVISIBLE)));
        // We say ourselves which characters belong together. Lines may break where HarfBuzz would join them.
        buffer.set_cluster_level(ClusterLevel::MonotoneCharacters);
        buffer.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
        buffer.set_direction(direction(request.rtl));
        buffer.set_script(script(request));
        buffer.set_language(self.language.clone());
    }

    /// Adds characters to the buffer. Their clusters are their numbers plus `shift`.
    fn add(&mut self, chars: &[Char], range: Range<usize>, shift: u32) {
        // Glyphs then always belong to whole characters as a person sees them.
        let mut cluster = range.start as u32;
        for i in range {
            if chars[i].starts_cluster() {
                cluster = i as u32;
            }
            self.buffer
                .push(chars[i].code(), cluster.wrapping_add(shift));
        }
    }

    /// Shapes a run at once.
    fn whole(&mut self, request: &Request<'_>, voice: usize, out: &mut Vec<Glyph>) {
        let (chars, range) = (request.chars, request.range.clone());
        self.start(request);
        // Letters at the edges take the form they would have within the text around them.
        if range.start > 0 {
            self.codes.clear();
            // The nearest comes first.
            self.codes.extend(
                chars[range.start.saturating_sub(5)..range.start]
                    .iter()
                    .rev()
                    .map(|c| c.code()),
            );
            self.buffer.set_pre_context_codepoints(&self.codes);
        }
        if range.end < chars.len() {
            self.codes.clear();
            self.codes.extend(
                chars[range.end..chars.len().min(range.end + 5)]
                    .iter()
                    .map(|c| c.code()),
            );
            self.buffer.set_post_context_codepoints(&self.codes);
        }
        self.add(chars, range, 0);
        self.run(request, voice);
        let scale = Scale::new(request.style.size);
        let glyphs = self.buffer.glyph_infos().iter();
        let first = out.len();
        out.extend(
            glyphs
                .zip(self.buffer.glyph_positions())
                .map(|(info, position)| scale.glyph(info, position)),
        );
        if request.font.places_marks() && !request.rtl {
            marks::place(request.font, request.style.size, chars, &mut out[first..]);
        }
    }

    /// Shapes what is in the buffer.
    fn run(&mut self, request: &Request<'_>, voice: usize) {
        let Some(model) = request.font.model() else {
            return;
        };
        let size = request.style.size;
        let Plan { key, plan, .. } = &self.plans[self.voices[voice].plan];
        let (features, count) = features(*key as u8);
        self.advances.voice.set(voice as u32);
        let widths = Widths::new(&self.advances, request.font, size);
        let shaper = widths.font(model);
        let (tracked_as, _) = request.font.shaper_tracking(size);
        let options = ShapeOptions::new()
            .plan(Some(plan))
            .features(&features[..count])
            .point_size(Some(tracked_as));
        if shape(&shaper, &mut self.buffer, options).is_err() {
            // Only happens when a plan doesn't fit, which would be our mistake.
            debug_assert!(false, "shaping failed");
            self.buffer.clear();
        }
    }

    /// Puts a run together from pieces that were shaped before. Returns false if it has to be shaped at once.
    fn pieces(&mut self, request: &Request<'_>, voice: usize, out: &mut Vec<Glyph>) -> bool {
        let first = out.len();
        if let Some(space) = self.space(request, voice)
            && self.join_words(request, voice, space, out)
        {
            return true;
        }
        out.truncate(first);
        let short = request.range.len() <= LONGEST;
        if short {
            self.piece(request, voice, request.range.clone(), out);
        }
        short
    }

    /// Adds words and the spaces between them, going from left to right as they are seen.
    fn join_words(
        &mut self,
        request: &Request<'_>,
        voice: usize,
        space: Glyph,
        out: &mut Vec<Glyph>,
    ) -> bool {
        let Range { start, end } = request.range;
        let (len, rtl) = (end - start, request.rtl);
        let at = |i: usize| if rtl { end - 1 - i } else { start + i };
        let blank = |i: usize| request.chars[at(i)].is_blank();
        let word_end = |from: usize| (from..len).find(|i| blank(*i)).unwrap_or(len);

        let mut i = 0;
        // Where the piece before starts, in the text and in `out`.
        let mut last = None;
        // Lines can't be cut before the next space without shaping again.
        let mut cut = 0;
        while i < len {
            if blank(i) {
                let mut glyph = space;
                glyph.cluster = at(i) as u32;
                if std::mem::take(&mut cut) != 0 {
                    glyph.set_unsafe();
                }
                out.push(glyph);
                i += 1;
                continue;
            }
            let (mut from, mut first) = (i, out.len());
            let mut to = word_end(i);
            loop {
                if to - from > LONGEST {
                    return false;
                }
                let range = if rtl {
                    end - to..end - from
                } else {
                    start + from..start + to
                };
                let flags = self.piece(request, voice, range, out);
                if flags & OPEN_LEFT != 0 {
                    // Try again together with the word on that side.
                    let Some(before) = last.take() else {
                        return false;
                    };
                    (from, first) = before;
                    out.truncate(first);
                } else if flags & OPEN_RIGHT != 0 {
                    while to < len && blank(to) {
                        to += 1;
                    }
                    to = word_end(to);
                } else if !rtl {
                    cut = flags & CUT;
                    break;
                } else {
                    // The space after it is on its left.
                    if let Some(glyph) = out[..first].last_mut().filter(|_| from > 0) {
                        glyph.bits = space.bits;
                        if flags & CUT != 0 {
                            glyph.set_unsafe();
                        }
                    }
                    break;
                }
            }
            last = Some((from, first));
            i = to;
        }
        true
    }

    /// Adds the glyphs of a part of a run that has the edges of the run or spaces around it, and returns flags. Adds
    /// nothing if it can't stand alone.
    fn piece(
        &mut self,
        request: &Request<'_>,
        voice: usize,
        range: Range<usize>,
        out: &mut Vec<Glyph>,
    ) -> u32 {
        let start = range.start as u32;
        let before = range.start > request.range.start;
        let after = range.end < request.range.end;
        let chars = &request.chars[range.clone()];
        let key = Key::new(voice as u16, before, after, chars);
        let place = match self.words.find(&key) {
            Some(place) => place,
            None => self.learn(request, voice, range, &key, (before, after)),
        };
        self.words.read(place, start, out)
    }

    /// Shapes a piece with two spaces on the sides that have one, and finds out if more could make a difference.
    fn learn(
        &mut self,
        request: &Request<'_>,
        voice: usize,
        range: Range<usize>,
        key: &Key<'_>,
        (before, after): (bool, bool),
    ) -> Place {
        let len = range.len() as u32;
        let chars = &request.chars[range.clone()];
        let shift = 2u32.wrapping_sub(range.start as u32);
        // What is around it doesn't matter, or there are spaces, which count as nothing.
        self.start(request);
        if before {
            self.buffer.push(0x20, 0);
            self.buffer.push(0x20, 1);
        }
        self.add(request.chars, range, shift);
        if after {
            self.buffer.push(0x20, len + 2);
            self.buffer.push(0x20, len + 3);
        }
        self.run(request, voice);

        let scale = Scale::new(request.style.size);
        let infos = self.buffer.glyph_infos();
        let positions = self.buffer.glyph_positions();
        let count = infos.len();
        let glyph = |n: usize| scale.glyph(&infos[n], &positions[n]);
        let space = self.voices[voice].space.flatten();
        let is_space = |n: usize, cluster: u32| {
            let glyph = glyph(n);
            space.is_some_and(|s| {
                Glyph {
                    bits: glyph.bits & !Glyph::UNSAFE,
                    ..glyph
                } == Glyph { cluster, ..s }
            })
        };
        // `outer` and `inner` are the numbers of the glyphs of the two spaces.
        let open_before = |outer: usize, inner: usize| {
            !is_space(outer, 0)
                || !is_space(inner, 1)
                || infos[outer].unsafe_to_concat()
                || infos[inner].unsafe_to_break()
        };
        let open_after = |outer: usize, inner: usize| {
            !is_space(outer, len + 3)
                || !is_space(inner, len + 2)
                || infos[outer].unsafe_to_concat()
        };
        let (left, right) = if request.rtl {
            (after, before)
        } else {
            (before, after)
        };
        let (left, right) = (usize::from(left) * 2, usize::from(right) * 2);
        let mut flags = 0;
        if count < left + right {
            // A space is gone.
            flags = if left > 0 { OPEN_LEFT } else { OPEN_RIGHT };
        } else if request.rtl {
            if after && open_after(0, 1) {
                flags |= OPEN_LEFT;
            }
            if before && open_before(count - 1, count - 2) {
                flags |= OPEN_RIGHT;
            }
            if after && infos[1].unsafe_to_break() {
                flags |= CUT;
            }
        } else {
            if before && open_before(0, 1) {
                flags |= OPEN_LEFT;
            }
            if after && open_after(count - 1, count - 2) {
                flags |= OPEN_RIGHT;
            }
            if after && infos[count - 2].unsafe_to_break() {
                flags |= CUT;
            }
        }
        let inside = if flags & (OPEN_LEFT | OPEN_RIGHT) == 0 {
            left..count - right
        } else {
            0..0
        };
        self.glyphs.clear();
        self.glyphs.extend(inside.map(|n| {
            let mut glyph = glyph(n);
            glyph.cluster = glyph.cluster.wrapping_sub(2);
            glyph
        }));
        if request.font.places_marks() && !request.rtl {
            marks::place(request.font, request.style.size, chars, &mut self.glyphs);
        }
        self.words.add(key, flags, &self.glyphs)
    }
}

/// True if a run looks the same whatever is around it. That only matters where letters connect or have a form for the
/// start of a word, and then only what touches it.
fn stands_alone(request: &Request<'_>) -> bool {
    let Range { start, end } = request.range;
    let touches = |c: Option<&Char>| c.is_some_and(|c| c.code() != 0x20);
    matches!(
        &request.script.tag(),
        b"Zyyy" | b"Latn" | b"Grek" | b"Cyrl" | b"Hani"
    ) || !touches(request.chars[..start].last()) && !touches(request.chars.get(end))
}

fn direction(rtl: bool) -> Direction {
    if rtl {
        Direction::RightToLeft
    } else {
        Direction::LeftToRight
    }
}

fn script(request: &Request<'_>) -> Option<harfrust::Script> {
    let tag = match &request.script.tag() {
        // The signs in Hebrew text can be from a font without Hebrew, where the shaper wouldn't kern them. It treats
        // Phoenician as any other script from right to left.
        b"Hebr" if !request.font.has('\u{5D0}') => *b"Phnx",
        tag => *tag,
    };
    harfrust::Script::from_iso15924_tag(Tag::new(&tag))
}

/// The features of a set, and how many there are.
fn features(set: u8) -> ([Feature; 4], usize) {
    let mut features = [Feature::new(Tag::new(b"tnum"), 1, ..); 4];
    let mut count = usize::from(set & TABULAR);
    if set & NO_LIGATURES != 0 {
        features[count] = Feature::new(Tag::new(b"liga"), 0, ..);
        features[count + 1] = Feature::new(Tag::new(b"clig"), 0, ..);
        count += 2;
    }
    if set & NO_CONTEXT != 0 {
        features[count] = Feature::new(Tag::new(b"calt"), 0, ..);
        count += 1;
    }
    (features, count)
}

/// Fractions of a px, as many as a large size leaves room for.
fn unit(size: f32) -> f32 {
    if size <= 2000.0 { 65536.0 } else { 4096.0 }
}

/// Turns what the shaper returns into glyphs with lengths in px.
struct Scale {
    px: f32,
}

impl Scale {
    fn new(size: f32) -> Self {
        Self {
            px: 1.0 / unit(size),
        }
    }

    fn advance(&self, units: i32) -> f32 {
        units as f32 * self.px
    }

    fn glyph(&self, info: &GlyphInfo, position: &GlyphPosition) -> Glyph {
        let mut glyph = Glyph::new(
            info.glyph_id,
            info.cluster,
            self.advance(position.x_advance),
        );
        glyph.dx = position.x_offset as f32 * self.px;
        // Not -0.
        glyph.dy = 0.0 - position.y_offset as f32 * self.px;
        if info.glyph_id == INVISIBLE {
            glyph.hide();
        }
        if info.unsafe_to_break() {
            glyph.set_unsafe();
        }
        glyph
    }
}

/// Advances that were asked for before. A variable font adds many numbers up for each.
struct Advances {
    /// The voice in use.
    voice: Cell<u32>,
    /// Voice and glyph, and the advance.
    known: Vec<Cell<(u32, i32)>>,
}

impl Default for Advances {
    fn default() -> Self {
        Self {
            voice: Cell::new(0),
            // There is no voice with this number.
            known: vec![Cell::new((u32::MAX, 0)); 512],
        }
    }
}

/// Answers what the shaper asks about a font at a size.
struct Widths<'a> {
    advances: &'a Advances,
    font: &'a Font,
    spacing: Spacing,
    size: f32,
    /// What the shaper itself adds, in px.
    added: f32,
}

impl<'a> Widths<'a> {
    fn new(advances: &'a Advances, font: &'a Font, size: f32) -> Self {
        Self {
            advances,
            font,
            spacing: Spacing::of(font, size),
            size,
            added: font.shaper_tracking(size).1,
        }
    }

    /// The advance of a glyph in the voice in use.
    fn get(&self, request: &Request<'_>, glyph: u32) -> i32 {
        request.font.model().map_or(0, |model| {
            self.glyph_h_advance(&self.font(model), GlyphId::new(glyph))
        })
    }

    /// The font as the shaper needs it.
    fn font<'b>(&'b self, model: &'b read_fonts::model::Font) -> ShaperFont<'b, 'b> {
        ShaperFont::new(model)
            .with_scale((self.size * unit(self.size)) as i32)
            .with_font_funcs(Some(self))
    }

    /// Adds the space that the glyphs of the font want around them. That has to happen before the shaper puts marks
    /// where letters are.
    fn spaced(&self, advance: i32) -> i32 {
        let unit = unit(self.size);
        match self.spacing.extra() {
            _ if advance == 0 => 0,
            Some(extra) => advance + ((extra - self.added) * unit).round() as i32,
            None => {
                let em = advance as f32 / (self.size * unit);
                (self.spacing.advance(em) * unit) as i32
            }
        }
    }
}

impl FontFuncs for Widths<'_> {
    fn glyph_h_advance(&self, font: &ShaperFont<'_, '_>, glyph: GlyphId) -> i32 {
        let (voice, id) = (self.advances.voice.get(), glyph.to_u32());
        let known = &self.advances.known;
        let known = &known[(id ^ voice.wrapping_mul(0x9D)) as usize % known.len()];
        let key = voice << 16 | id;
        let (at, advance) = known.get();
        if at == key && id < 1 << 16 {
            return advance;
        }
        let advance = if self.font.is_overlay(glyph) {
            0
        } else {
            self.spaced(font.default_glyph_h_advance(glyph))
        };
        if id < 1 << 16 {
            known.set((key, advance));
        }
        advance
    }
}
