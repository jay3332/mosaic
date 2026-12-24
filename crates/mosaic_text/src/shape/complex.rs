//! Shaping with every rule a font has: ligatures, contextual forms, marks, reordering.
//!
//! Text is made of the same words over and over, so words are kept once they are shaped. That is only right if a word
//! looks the same in every text. Fonts may have rules that reach across spaces, for kerning with the space or for
//! forms that depend on the next word. The shaper tells how far it looked while it applied them: a word is shaped
//! with two spaces next to it, and if nothing looked at the outer one, nothing further away can matter. If something
//! did, the word is shaped together with the one next to it, and in the last resort the whole run is shaped at once.

use super::{
    Glyph, Request, track,
    words::{CUT, Key, LONGEST, OPEN_LEFT, OPEN_RIGHT, Place, Words},
};
use crate::{font::Font, paragraph::Char};
use harfrust::{
    Buffer, BufferFlags, ClusterLevel, Direction, Feature, FontFuncs, GlyphId, GlyphInfo,
    GlyphPosition, Language, ShapeOptions, ShapePlan, ShaperFont, Tag, shape,
};
use std::{cell::Cell, ops::Range, str::FromStr};

const TABULAR: u8 = 1;
const NO_LIGATURES: u8 = 2;
const RTL: u8 = 4;

/// Stands for characters that aren't drawn. No font has as many glyphs.
const INVISIBLE: u32 = 0xFF_FFFF;

/// Bytes for shaped words, unless an app says otherwise.
const WORDS: usize = 256 << 10;

/// A font at a size, with its rules for a script, a direction and a set of features.
struct Voice {
    key: u64,
    /// Number of its plan.
    plan: usize,
    /// What a space becomes. None if the rules for it look at what is next to it, so that no word stands alone.
    space: Option<Glyph>,
}

/// Which lookups of a font apply to a script, a direction and a set of features.
struct Plan {
    /// The part of a voice's key without the size.
    key: u32,
    plan: ShapePlan,
}

/// Keeps what is expensive to make.
pub(crate) struct Shaper {
    buffer: Buffer,
    plans: Vec<Plan>,
    voices: Vec<Voice>,
    words: Words,
    advances: Advances,
    locale: Box<str>,
    language: Option<Language>,
    // Memory that is used again.
    codes: Vec<u32>,
    glyphs: Vec<Glyph>,
}

impl Default for Shaper {
    fn default() -> Self {
        Self {
            buffer: Buffer::new(),
            plans: Vec::new(),
            voices: Vec::new(),
            words: Words::new(WORDS),
            advances: Advances::default(),
            locale: "".into(),
            language: None,
            codes: Vec::new(),
            glyphs: Vec::new(),
        }
    }
}

impl Shaper {
    /// Limits the memory for shaped words, and empties it.
    pub fn set_limit(&mut self, bytes: usize) {
        self.words = Words::new(bytes);
    }

    /// Adds the glyphs of a run to `out`, from left to right.
    pub fn shape(&mut self, request: &Request<'_>, out: &mut Vec<Glyph>) {
        let first = out.len();
        let (size, rtl) = (request.style.size, request.rtl);
        if request.font.model.is_none() {
            for i in request.range.clone() {
                out.push(Glyph::new(0, i as u32, size * 0.6));
            }
            if rtl {
                out[first..].reverse();
            }
            return track(&mut out[first..], request.tracking(), rtl);
        }
        if *self.locale != *request.locale {
            self.locale = request.locale.into();
            self.language = Language::from_str(request.locale).ok();
            self.plans.clear();
            self.forget();
        }
        let voice = self.voice(request);
        if !stands_alone(request) || !self.pieces(request, voice, out) {
            out.truncate(first);
            self.whole(request, voice, out);
        }
        track(&mut out[first..], request.tracking(), rtl);
    }

    fn forget(&mut self) {
        self.voices.clear();
        self.words.clear();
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
        if request.rtl {
            set |= RTL;
        }
        let rules = u32::from(request.id.0) << 16
            | u32::from(request.script.index()) << 8
            | u32::from(set);
        let key = u64::from(request.style.size.to_bits()) << 32 | u64::from(rules);
        if let Some(n) = self.voices.iter().position(|v| v.key == key) {
            return n;
        }

        // An app has a few text styles. This many only come from sizes that are animated.
        if self.voices.len() >= 256 {
            self.forget();
        }
        let plan = match self.plans.iter().position(|p| p.key == rules) {
            Some(n) => n,
            None => {
                if let Some(model) = &request.font.model {
                    let (features, count) = features(set);
                    let plan = ShapePlan::new(
                        model,
                        direction(request.rtl),
                        script(request),
                        self.language.as_ref(),
                        &features[..count],
                    );
                    self.plans.push(Plan { key: rules, plan });
                }
                self.plans.len() - 1
            }
        };
        self.voices.push(Voice {
            key,
            plan,
            space: None,
        });
        let voice = self.voices.len() - 1;
        self.start(request);
        self.buffer.set_direction(Direction::Invalid);
        self.buffer.guess_segment_properties();
        if !request.rtl && self.buffer.direction() == Direction::RightToLeft {
            // A script that is read from the right, going the other way. Which way it is shaped then depends on whether
            // there are only digits in the whole run.
            return voice;
        }
        self.start(request);
        self.buffer.push(0x20, 0);
        self.run(request, voice);
        if let ([info], [position]) = (self.buffer.glyph_infos(), self.buffer.glyph_positions())
            && !info.unsafe_to_concat()
        {
            let space = Scale::new(request.font, request.style.size).glyph(info, position);
            self.voices[voice].space = Some(space);
        }
        voice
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
        let scale = Scale::new(request.font, request.style.size);
        let glyphs = self.buffer.glyph_infos().iter();
        out.extend(
            glyphs
                .zip(self.buffer.glyph_positions())
                .map(|(info, position)| scale.glyph(info, position)),
        );
    }

    /// Shapes what is in the buffer.
    fn run(&mut self, request: &Request<'_>, voice: usize) {
        let Some(model) = &request.font.model else {
            return;
        };
        let size = request.style.size;
        let Plan { key, plan } = &self.plans[self.voices[voice].plan];
        let (features, count) = features(*key as u8);
        self.advances.voice.set(voice as u32);
        let shaper = ShaperFont::new(model)
            .with_scale((size * unit(size)) as i32)
            .with_font_funcs(Some(&self.advances));
        let options = ShapeOptions::new()
            .plan(Some(plan))
            .features(&features[..count])
            .point_size(Some(size));
        if shape(&shaper, &mut self.buffer, options).is_err() {
            // Only happens when a plan doesn't fit, which would be our mistake.
            debug_assert!(false, "shaping failed");
            self.buffer.clear();
        }
    }

    /// Puts a run together from pieces that were shaped before. Returns false if it has to be shaped at once.
    fn pieces(&mut self, request: &Request<'_>, voice: usize, out: &mut Vec<Glyph>) -> bool {
        let first = out.len();
        if let Some(space) = self.voices[voice].space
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

        let scale = Scale::new(request.font, request.style.size);
        let infos = self.buffer.glyph_infos();
        let positions = self.buffer.glyph_positions();
        let count = infos.len();
        let glyph = |n: usize| scale.glyph(&infos[n], &positions[n]);
        let space = self.voices[voice].space;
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
    harfrust::Script::from_iso15924_tag(Tag::new(&request.script.tag()))
}

/// The features of a set, and how many there are.
fn features(set: u8) -> ([Feature; 3], usize) {
    let mut features = [Feature::new(Tag::new(b"tnum"), 1, ..); 3];
    let mut count = usize::from(set & TABULAR);
    if set & NO_LIGATURES != 0 {
        features[count] = Feature::new(Tag::new(b"liga"), 0, ..);
        features[count + 1] = Feature::new(Tag::new(b"clig"), 0, ..);
        count += 2;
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
    /// What bold letters made by the painter need more.
    extra: f32,
}

impl Scale {
    fn new(font: &Font, size: f32) -> Self {
        Self {
            px: 1.0 / unit(size),
            extra: font.extra_advance(size),
        }
    }

    fn glyph(&self, info: &GlyphInfo, position: &GlyphPosition) -> Glyph {
        let mut advance = position.x_advance as f32 * self.px;
        if advance != 0.0 {
            advance += self.extra;
        }
        let mut glyph = Glyph::new(info.glyph_id, info.cluster, advance);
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

impl FontFuncs for Advances {
    fn glyph_h_advance(&self, font: &ShaperFont<'_, '_>, glyph: GlyphId) -> i32 {
        let (voice, id) = (self.voice.get(), glyph.to_u32());
        let known = &self.known[(id ^ voice.wrapping_mul(0x9D)) as usize % self.known.len()];
        let key = voice << 16 | id;
        let (at, advance) = known.get();
        if at == key && id < 1 << 16 {
            return advance;
        }
        let advance = font.default_glyph_h_advance(glyph);
        if id < 1 << 16 {
            known.set((key, advance));
        }
        advance
    }
}
