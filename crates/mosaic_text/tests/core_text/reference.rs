//! What Core Text makes of a text, for comparison.
//!
//! Everything it returns is plain data, with positions in Unicode scalar values and y going down, as in this crate.

use mosaic_text::{Generic, OutlineSink};
use objc2_core_foundation::{
    CFArray, CFAttributedString, CFDictionary, CFNumber, CFRange, CFRetained, CFString, CFType,
    CGPoint, CGSize,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo, CGPath,
    CGPathElement, CGPathElementType, kCGColorSpaceSRGB,
};
use objc2_core_text::{
    CTFont, CTFontOrientation, CTFontSymbolicTraits, CTFontTableOptions, CTLine, CTRun,
    CTTypesetter, kCTFontAttributeName, kCTFontTraitsAttribute, kCTFontWeightTrait,
    kCTLanguageAttributeName, kCTTrackingAttributeName,
};
use std::{ffi::c_void, ptr::NonNull};

/// How a text looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub family: Generic,
    pub size: f32,
    /// As in CSS.
    pub weight: u16,
    pub italic: bool,
    pub tracking: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            family: Generic::System,
            size: 16.0,
            weight: 400,
            italic: false,
            tracking: 0.0,
        }
    }
}

/// Glyphs of one font next to each other.
pub struct Run {
    pub font: CFRetained<CTFont>,
    pub glyphs: Vec<Glyph>,
}

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub advance: f32,
    /// First character it belongs to.
    pub at: usize,
}

/// Starts this program again for each of some lists of languages, as if they were those of the user. In there it
/// returns that list, and outside it ends the program. Settings that are changed while a program runs don't last.
pub fn in_languages(all: &[&str]) -> String {
    const SETTING: &str = "-AppleLanguages";
    let args: Vec<String> = std::env::args().collect();
    if let Some(at) = args.iter().position(|a| a == SETTING) {
        return args[at + 1].trim_matches(['(', ')']).into();
    }
    let mut failed = false;
    for languages in all {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(&args[1..])
            .args([SETTING, &format!("({languages})")])
            .status()
            .unwrap();
        failed |= !status.success();
    }
    std::process::exit(failed.into())
}

/// The number that the system has for each weight of CSS, `NSFontWeightUltraLight` to `NSFontWeightBlack`.
fn weight(css: u16) -> f64 {
    const NAMED: [f64; 9] = [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62];
    assert!(
        css.is_multiple_of(100) && (100..=900).contains(&css),
        "no name for {css}"
    );
    NAMED[usize::from(css / 100) - 1]
}

/// The font that an app gets for a look.
pub fn font(look: &Look) -> CFRetained<CTFont> {
    // What `NSFontDescriptor.withDesign` does. Browsers use the same names.
    let design = match look.family {
        Generic::System => "NSCTFontUIFontDesignDefault",
        Generic::Mono => "NSCTFontUIFontDesignMonospaced",
        Generic::Serif => "NSCTFontUIFontDesignSerif",
        Generic::Rounded => "NSCTFontUIFontDesignRounded",
    };
    // SAFETY: the dictionaries have the keys and types that the documentation asks for, and the matrix may be null.
    unsafe {
        let base = CTFont::new_ui_font_for_language(
            objc2_core_text::CTFontUIFontType::System,
            f64::from(look.size),
            None,
        )
        .expect("a system font");
        let weight = CFNumber::new_f64(weight(look.weight));
        let (design_key, design) = (
            CFString::from_static_str("NSCTFontUIFontDesignTrait"),
            CFString::from_static_str(design),
        );
        let mut keys: Vec<&CFString> = vec![kCTFontWeightTrait, &design_key];
        let mut values: Vec<&CFType> = vec![&weight, &design];
        let slant_key = objc2_core_text::kCTFontSymbolicTrait;
        let slant = CFNumber::new_i64(i64::from(CTFontSymbolicTraits::TraitItalic.0));
        if look.italic {
            keys.push(slant_key);
            values.push(&slant);
        }
        let traits = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
        let attributes = CFDictionary::<CFString, CFType>::from_slices(
            &[kCTFontTraitsAttribute],
            &[(*traits).as_ref()],
        );
        let descriptor = base
            .font_descriptor()
            .copy_with_attributes(attributes.as_opaque());
        CTFont::with_font_descriptor(&descriptor, f64::from(look.size), std::ptr::null())
    }
}

fn attributed(text: &str, look: &Look, language: Option<&str>) -> CFRetained<CFAttributedString> {
    let font = font(look);
    let tracking = CFNumber::new_f64(f64::from(look.tracking));
    let language = language.map(CFString::from_str);
    // SAFETY: the keys have values of the types that the documentation asks for.
    unsafe {
        let mut keys: Vec<&CFString> = vec![kCTFontAttributeName];
        let mut values: Vec<&CFType> = vec![&font];
        if look.tracking != 0.0 {
            keys.push(kCTTrackingAttributeName);
            values.push(&tracking);
        }
        if let Some(language) = &language {
            keys.push(kCTLanguageAttributeName);
            values.push(language);
        }
        let attributes = CFDictionary::<CFString, CFType>::from_slices(&keys, &values);
        CFAttributedString::new(
            None,
            Some(&CFString::from_str(text)),
            Some(attributes.as_opaque()),
        )
        .expect("memory")
    }
}

/// For each unit of UTF-16, and one past the end, the number of the character it belongs to.
fn characters(text: &str) -> Vec<usize> {
    let mut out: Vec<usize> = text
        .chars()
        .enumerate()
        .flat_map(|(n, c)| std::iter::repeat_n(n, c.len_utf16()))
        .collect();
    out.push(text.chars().count());
    out
}

/// A text on one line, from left to right, and its width.
pub fn line(text: &str, look: &Look) -> (Vec<Run>, f32) {
    let at = characters(text);
    // SAFETY: every buffer has a place for each glyph of its run, and the pointers to bounds may be null.
    unsafe {
        let line = CTLine::with_attributed_string(&attributed(text, look, None));
        let width = line.typographic_bounds(
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        let runs = CFRetained::cast_unchecked::<CFArray<CTRun>>(line.glyph_runs());
        let runs = runs
            .iter()
            .map(|run| {
                let count = run.glyph_count() as usize;
                let all = CFRange::new(0, 0);
                let mut ids = vec![0u16; count];
                let mut places = vec![CGPoint::ZERO; count];
                let mut sizes = vec![CGSize::ZERO; count];
                let mut indices = vec![0isize; count];
                if count > 0 {
                    run.glyphs(all, NonNull::from(&mut ids[0]));
                    run.positions(all, NonNull::from(&mut places[0]));
                    run.advances(all, NonNull::from(&mut sizes[0]));
                    run.string_indices(all, NonNull::from(&mut indices[0]));
                }
                let attributes =
                    CFRetained::cast_unchecked::<CFDictionary<CFString, CFType>>(run.attributes());
                let font = attributes
                    .get(kCTFontAttributeName)
                    .and_then(|f| f.downcast::<CTFont>().ok())
                    .expect("every run has a font");
                let glyphs = (0..count)
                    .map(|n| Glyph {
                        id: ids[n].into(),
                        x: places[n].x as f32,
                        y: -places[n].y as f32,
                        advance: sizes[n].width as f32,
                        at: at[indices[n] as usize],
                    })
                    .collect();
                Run { font, glyphs }
            })
            .collect();
        (runs, width as f32)
    }
}

/// Where the lines of a text end in a width, in characters.
pub fn breaks(text: &str, look: &Look, language: Option<&str>, width: f32) -> Vec<usize> {
    let at = characters(text);
    let mut out = Vec::new();
    let mut from = 0;
    // SAFETY: the start is always inside of the text.
    unsafe {
        let typesetter = CTTypesetter::with_attributed_string(&attributed(text, look, language));
        while from + 1 < at.len() {
            let len = typesetter.suggest_line_break(from as isize, f64::from(width));
            from += len.max(1) as usize;
            out.push(at[from]);
        }
    }
    out
}

/// The font that is taken for a character when the first one lacks it. None if there is no font at all.
pub fn font_for(font: &CTFont, c: char) -> Option<CFRetained<CTFont>> {
    // The bindings say that there always is one.
    unsafe extern "C-unwind" {
        fn CTFontCreateForString(
            font: &CTFont,
            string: &CFString,
            range: CFRange,
        ) -> Option<NonNull<CTFont>>;
    }
    let string = CFString::from_str(c.encode_utf8(&mut [0; 4]));
    // SAFETY: the range is that of the string, and what is returned belongs to the caller.
    unsafe {
        CTFontCreateForString(font, &string, CFRange::new(0, c.len_utf16() as isize))
            .map(|font| CFRetained::from_raw(font))
    }
}

/// Name, for messages.
pub fn name(font: &CTFont) -> String {
    // SAFETY: there is nothing to keep to.
    unsafe { font.post_script_name() }.to_string()
}

/// A table of the font file.
pub fn table(font: &CTFont, tag: &[u8; 4]) -> Vec<u8> {
    // SAFETY: there is nothing to keep to.
    unsafe { font.table(u32::from_be_bytes(*tag), CTFontTableOptions::empty()) }
        .map(|data| data.to_vec())
        .unwrap_or_default()
}

/// In px.
pub fn size(font: &CTFont) -> f32 {
    // SAFETY: there is nothing to keep to.
    unsafe { font.size() as f32 }
}

/// How wide the font itself says that a glyph is, in em.
pub fn natural_width(font: &CTFont, glyph: u32) -> f32 {
    let short = |table: &[u8], at: usize| {
        let bytes = table.get(at..at + 2).unwrap_or(&[0; 2]);
        f32::from(u16::from_be_bytes([bytes[0], bytes[1]]))
    };
    let count = short(&table(font, b"hhea"), 34) as usize;
    let at = (glyph as usize).min(count.max(1) - 1) * 4;
    short(&table(font, b"hmtx"), at) / short(&table(font, b"head"), 18)
}

/// Ascent, descent, gap, height of x and of capital letters.
pub fn metrics(font: &CTFont) -> [f32; 5] {
    // SAFETY: there is nothing to keep to.
    unsafe {
        [
            font.ascent(),
            font.descent(),
            font.leading(),
            font.x_height(),
            font.cap_height(),
        ]
    }
    .map(|v| v as f32)
}

/// The settings of a variable font that aren't the usual ones.
pub fn variation(font: &CTFont) -> Vec<(String, f32)> {
    // SAFETY: keys and values of this dictionary are numbers.
    let Some(settings) = (unsafe {
        font.variation()
            .map(|v| CFRetained::cast_unchecked::<CFDictionary<CFNumber, CFNumber>>(v))
    }) else {
        return Vec::new();
    };
    let (keys, values) = settings.to_vecs();
    let mut out: Vec<(String, f32)> = keys
        .iter()
        .zip(&values)
        .filter_map(|(key, value)| {
            let tag = (key.as_i64()? as u32).to_be_bytes();
            Some((String::from_utf8_lossy(&tag).into(), value.as_f64()? as f32))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// The box of a glyph: left, top, width and height.
pub fn bounds(font: &CTFont, glyph: u32) -> [f32; 4] {
    let mut glyph = glyph as u16;
    // SAFETY: there is one glyph, and no place for a box of each.
    let r = unsafe {
        font.bounding_rects_for_glyphs(
            CTFontOrientation::Horizontal,
            NonNull::from(&mut glyph),
            std::ptr::null_mut(),
            1,
        )
    };
    let (x, y) = (r.origin.x as f32, r.origin.y as f32);
    let (width, height) = (r.size.width as f32, r.size.height as f32);
    [x, -y - height, width, height]
}

/// The pixels of a glyph whose box is a square, drawn with `side` pixels: rows of blue, green, red and alpha,
/// premultiplied.
pub fn picture(font: &CTFont, glyph: u32, side: usize) -> Vec<u8> {
    let [left, top, width, height] = bounds(font, glyph).map(f64::from);
    let mut pixels = vec![0u8; side * side * 4];
    let layout = CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0;
    let (mut glyph, mut at) = (glyph as u16, CGPoint::new(-left, top + height));
    // SAFETY: the pixels have the size that is given here and live longer than what draws into them, and there is one
    // glyph with one place.
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB));
        let context = CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            side,
            side,
            8,
            side * 4,
            space.as_deref(),
            layout,
        )
        .expect("a place to draw");
        let scale = side as f64 / width;
        CGContext::scale_ctm(Some(&context), scale, scale);
        font.draw_glyphs(
            NonNull::from(&mut glyph),
            NonNull::from(&mut at),
            1,
            &context,
        );
    }
    pixels
}

/// Sends the shape of a glyph to `sink`. Returns false if it has none.
pub fn outline(font: &CTFont, glyph: u32, mut sink: &mut dyn OutlineSink) -> bool {
    unsafe extern "C-unwind" fn add(sink: *mut c_void, element: NonNull<CGPathElement>) {
        // SAFETY: it is the pointer from below, and an element has as many points as its kind needs.
        unsafe {
            let sink = &mut *sink.cast::<&mut dyn OutlineSink>();
            let element = element.as_ref();
            let p = |n: usize| {
                let p = element.points.add(n).read();
                (p.x as f32, -p.y as f32)
            };
            match element.r#type {
                CGPathElementType::MoveToPoint => sink.move_to(p(0).0, p(0).1),
                CGPathElementType::AddLineToPoint => sink.line_to(p(0).0, p(0).1),
                CGPathElementType::AddQuadCurveToPoint => {
                    sink.quad_to(p(0).0, p(0).1, p(1).0, p(1).1);
                }
                CGPathElementType::AddCurveToPoint => {
                    sink.cubic_to(p(0).0, p(0).1, p(1).0, p(1).1, p(2).0, p(2).1);
                }
                _ => sink.close(),
            }
        }
    }
    // SAFETY: the matrix may be null, and the function gets the pointer that it expects, during this call only.
    unsafe {
        let Some(path) = font.path_for_glyph(glyph as u16, std::ptr::null()) else {
            return false;
        };
        CGPath::apply(Some(&path), (&raw mut sink).cast(), Some(add));
    }
    true
}
