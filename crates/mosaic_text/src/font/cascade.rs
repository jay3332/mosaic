//! Where the systems of Apple look for a character that the font of the text doesn't have, and in which order: the
//! first font with the character is used. The order is that of `CTFontCopyDefaultCascadeListForLanguages`, with the
//! fonts that stand for several others replaced by those. The example `core_text` compares the results.

use super::{
    Generic,
    system::{Candidate, Region, language_is},
};

/// A family that has all characters of some scripts, which are looked for there first. That saves reading the fonts
/// before it in the order.
const fn main(
    scripts: &'static [&'static [u8; 4]],
    family: &'static str,
    files: &'static [&'static str],
) -> Candidate {
    Candidate {
        family,
        files,
        scripts,
    }
}

const fn family(family: &'static str) -> Candidate {
    main(&[], family, &[])
}

const fn files(family: &'static str, files: &'static [&'static str]) -> Candidate {
    main(&[], family, files)
}

type List = &'static [Candidate];

/// Scripts that every region of the Chinese characters has.
const HAN: &[&[u8; 4]] = &[b"Hani", b"Bopo"];
const JAPANESE: &[&[u8; 4]] = &[b"Hani", b"Hira", b"Kana"];
const EAST: &[&[u8; 4]] = &[b"Hani", b"Hira", b"Kana", b"Bopo"];

const SANS_GB: &str = ".Hiragino Sans GB Interface";
const PINGFANG: &str = ".PingFang SC";

/// On a Mac in Japan, two families share the Chinese characters that Japanese doesn't have. The first only has two
/// weights, and the other is used for those that are far from both. An iPhone has neither for this.
pub(crate) fn has_weight(family: &str, weight: u16) -> bool {
    let far = matches!(weight, ..400 | 500);
    match family {
        SANS_GB => !far,
        PINGFANG => far && cfg!(target_os = "macos"),
        _ => true,
    }
}

const FIRST: List = &[
    main(&[b"Geor"], ".SF Georgian", &["sfgeorgian"]),
    files("Helvetica Neue", &["helveticaneue"]),
];
const FIRST_SERIF: List = &[family("Times New Roman")];
const FIRST_ROUNDED: List = &[files("System Font", &["sfns", "sfui"])];
const FIRST_MONO: List = &[
    family("Menlo"),
    family("Monaco"),
    main(&[b"Arab", b"Hebr"], "Courier New", &["couriernew"]),
    family("Helvetica"),
];

/// These are only used for some of what they have.
const DINGBATS: List = &[family("Zapf Dingbats")];
const MATH: List = &[family("Apple Symbols")];

const ARABIC: List = &[
    main(&[b"Arab"], ".SF Arabic", &["sfarabic"]),
    files(".Geeza Pro Interface", &["geezapro"]),
];
const ARABIC_ROUNDED: List = &[
    main(&[b"Arab"], ".SF Arabic Rounded", &["sfarabicrounded"]),
    files(".Geeza Pro Interface", &["geezapro"]),
];
const URDU: List = &[main(
    &[b"Arab"],
    ".Noto Nastaliq Urdu UI",
    &["notonastaliq"],
)];

/// Fonts for the characters of a region, with those of older systems at the end.
const fn regional(region: Region) -> List {
    match region {
        Region::China => {
            const {
                &[
                    main(HAN, ".PingFang UI SC", &["pingfang"]),
                    main(EAST, ".CJK Symbols Fallback SC", &["cjksymbols"]),
                    main(HAN, "PingFang SC", &["pingfang"]),
                ]
            }
        }
        Region::Taiwan => {
            const {
                &[
                    main(HAN, ".PingFang UI TC", &["pingfang"]),
                    main(EAST, ".CJK Symbols Fallback TC", &["cjksymbols"]),
                    main(HAN, "PingFang TC", &["pingfang"]),
                ]
            }
        }
        Region::HongKong => {
            const {
                &[
                    main(HAN, ".PingFang UI HK", &["pingfang"]),
                    main(EAST, ".CJK Symbols Fallback HK", &["cjksymbols"]),
                    main(HAN, "PingFang HK", &["pingfang"]),
                ]
            }
        }
        Region::Macao => {
            const {
                &[
                    main(HAN, ".PingFang UI MO", &["pingfang"]),
                    main(EAST, ".CJK Symbols Fallback MO", &["cjksymbols"]),
                    main(HAN, "PingFang MO", &["pingfang"]),
                ]
            }
        }
        Region::Japan => {
            const {
                &[
                    main(
                        JAPANESE,
                        ".Hiragino Kaku Gothic Interface",
                        &[
                            "w0",
                            "w1",
                            "w2",
                            "w3",
                            "w4",
                            "w5",
                            "w6",
                            "w7",
                            "w8",
                            "w9",
                            "hiraginokakugothic",
                        ],
                    ),
                    main(HAN, SANS_GB, &["hiraginosansgb"]),
                    main(HAN, PINGFANG, &["pingfang"]),
                ]
            }
        }
        Region::Korea => {
            const {
                &[main(
                    &[b"Hang", b"Hani", b"Hira", b"Kana"],
                    ".Apple SD Gothic NeoI",
                    &["applesdgothicneo"],
                )]
            }
        }
    }
}

const fn regional_serif(region: Region) -> List {
    match region {
        Region::China => const { &[main(EAST, "Songti SC", &["songti"])] },
        Region::Taiwan | Region::HongKong | Region::Macao => {
            const { &[main(EAST, "Songti TC", &["songti"])] }
        }
        // The files have Japanese names, of which only the end is in ASCII.
        Region::Japan => {
            const {
                &[main(
                    JAPANESE,
                    "Hiragino Mincho ProN",
                    &["pron", "hiraginomincho"],
                )]
            }
        }
        Region::Korea => {
            const {
                &[main(
                    &[b"Hang", b"Hani", b"Hira", b"Kana"],
                    "AppleMyungjo",
                    &[],
                )]
            }
        }
    }
}

const INDIC: List = &[
    main(&[b"Deva"], ".SF Devanagari", &["sfindia"]),
    main(&[b"Beng"], ".SF Bangla", &["sfindia"]),
    main(&[b"Taml"], ".SF Tamil", &["sfindia"]),
    main(&[b"Telu"], ".SF Telugu", &["sfindia"]),
    main(&[b"Knda"], ".SF Kannada", &["sfindia"]),
    main(&[b"Mlym"], ".SF Malayalam", &["sfindia"]),
    main(&[b"Gujr"], ".SF Gujarati", &["sfindia"]),
    main(&[b"Guru"], ".SF Gurmukhi", &["sfindia"]),
    main(&[b"Orya"], ".SF Odia", &["sfindia"]),
];

const MYANMAR: List = &[
    main(&[b"Mymr"], "Noto Sans Myanmar", &[]),
    files("Noto Sans Zawgyi", &["notosansmyanmar"]),
    main(&[b"Hebr"], ".SF Hebrew", &["sfhebrew"]),
];
const MYANMAR_ROUNDED: List = &[
    main(&[b"Mymr"], "Noto Sans Myanmar", &[]),
    files("Noto Sans Zawgyi", &["notosansmyanmar"]),
    main(&[b"Hebr"], ".SF Hebrew Rounded", &["sfhebrewrounded"]),
];
const MYANMAR_SERIF: List = &[
    main(&[b"Mymr"], "Noto Serif Myanmar", &[]),
    files("Noto Sans Zawgyi", &["notosansmyanmar"]),
    files(".SF Hebrew", &["sfhebrew"]),
];

const THAI: List = &[main(&[b"Thai"], ".ThonburiUI", &["thonburi"])];
const THAI_MONO: List = &[
    main(&[b"Thai"], "Ayuthaya", &[]),
    main(&[b"Tibt"], "Kailasa", &[]),
];

const SOUTHERN: List = &[
    files("Kohinoor Devanagari", &["kohinoor"]),
    main(&[b"Tibt"], "Kokonor", &[]),
    main(&[b"Tibt"], "Kailasa", &[]),
    family("Kohinoor Bangla"),
    family("Kohinoor Gujarati"),
    family("Mukta Mahee"),
    family("Noto Sans Kannada"),
    main(&[b"Khmr"], "Khmer Sangam MN", &[]),
    main(&[b"Laoo"], "Lao Sangam MN", &[]),
    family("Malayalam Sangam MN"),
    family("Noto Sans Oriya"),
    main(&[b"Sinh"], "Sinhala Sangam MN", &[]),
];
const SOUTHERN_SERIF: List = &[
    family("ITF Devanagari"),
    main(&[b"Tibt"], "Kokonor", &[]),
    main(&[b"Tibt"], "Kailasa", &[]),
    family("Kohinoor Bangla"),
    family("Kohinoor Gujarati"),
    family("Mukta Mahee"),
    family("Kannada MN"),
    main(&[b"Khmr"], "Khmer MN", &[]),
    main(&[b"Laoo"], "Lao MN", &[]),
    family("Malayalam MN"),
    family("Oriya MN"),
    main(&[b"Sinh"], "Sinhala MN", &[]),
    main(&[b"Geor"], ".SF Georgian", &["sfgeorgian"]),
];

const ARMENIAN: List = &[
    main(&[b"Armn"], ".SF Armenian", &["sfarmenian"]),
    files(".Lucida Grande UI", &["lucidagrande"]),
];
const ARMENIAN_ROUNDED: List = &[
    main(&[b"Geor"], ".SF Georgian Rounded", &["sfgeorgianrounded"]),
    main(&[b"Armn"], ".SF Armenian Rounded", &["sfarmenianrounded"]),
    files(".Lucida Grande UI", &["lucidagrande"]),
];
const ARMENIAN_MONO: List = &[family("Lucida Grande")];

const LAST: List = &[
    family("Tamil Sangam MN"),
    family("Kohinoor Telugu"),
    family("Noto Sans Armenian"),
    main(&[b"Cans"], "Euphemia UCAS", &["euphemia"]),
    family("Helvetica"),
    family("Menlo"),
    main(&[b"Brai"], "Apple Braille", &[]),
    family("Apple Symbols"),
    family("STIX Two Math"),
    main(&[b"Cher"], "Galvji", &[]),
    main(&[b"Ethi"], "Kefa III", &["kefa"]),
    files(".Apple Color Emoji UI", &["applecoloremoji"]),
];

/// An iPhone has fewer fonts, and nearly the same order for each design.
mod phone {
    use super::*;

    pub const FIRST: List = &[
        main(&[b"Geor"], ".SF Georgian", &["sfgeorgian"]),
        files("Helvetica Neue", &["helveticaneue"]),
    ];
    pub const FIRST_ROUNDED: List = &[
        main(&[b"Geor"], ".SF Georgian Rounded", &["sfgeorgianrounded"]),
        files("Helvetica Neue", &["helveticaneue"]),
    ];
    pub const FIRST_MONO: List = &[
        family("Menlo"),
        main(&[b"Arab", b"Hebr"], "Courier New", &["couriernew"]),
        family("Helvetica"),
    ];
    pub const FIRST_SERIF: List = &[
        main(&[b"Hebr"], "Times New Roman", &["timesnewroman"]),
        main(&[b"Geor"], ".SF Georgian", &["sfgeorgian"]),
        family("Helvetica"),
    ];
    pub const ARABIC: List = &[
        main(&[b"Arab"], ".SF Arabic", &["sfarabic"]),
        family("Damascus"),
    ];
    pub const ARABIC_ROUNDED: List = &[
        main(&[b"Arab"], ".SF Arabic Rounded", &["sfarabicrounded"]),
        family("Damascus"),
    ];
    pub const ARMENIAN: List = &[main(&[b"Armn"], ".SF Armenian", &["sfarmenian"])];
    pub const ARMENIAN_ROUNDED: List = &[main(
        &[b"Armn"],
        ".SF Armenian Rounded",
        &["sfarmenianrounded"],
    )];
    pub const LAST: List = &[
        family("Tamil Sangam MN"),
        family("Kohinoor Telugu"),
        family("Noto Sans Armenian"),
        main(&[b"Cans"], "Euphemia UCAS", &["euphemia"]),
        family("Menlo"),
        family("Apple Symbols"),
        family("Arial"),
        family("STIX Two Math"),
        files(".Hiragino Kaku Gothic Interface", &["hiraginokakugothic"]),
        files("Helvetica Neue", &["helveticaneue"]),
        main(&[b"Ethi"], "Kefa III", &["kefa"]),
        main(&[b"Cher"], "Galvji", &[]),
        // For old and rare letters of Greek and Cyrillic.
        family("Charter"),
        files("DIN Condensed", &["dincondensed"]),
        files(".Apple Color Emoji UI", &["applecoloremoji"]),
    ];
}

/// The families for a character in text of one of the generic ones, best first. `languages` are those of the user.
pub(crate) fn cascade(c: char, design: Generic, languages: &str) -> Vec<&'static Candidate> {
    let mac = cfg!(target_os = "macos");
    let arabic = match design {
        Generic::Rounded if mac => ARABIC_ROUNDED,
        Generic::Rounded => phone::ARABIC_ROUNDED,
        _ if mac => ARABIC,
        _ => phone::ARABIC,
    };
    let urdu = languages.split(',').any(|l| language_is(l, "ur"));
    let mut parts = vec![
        match design {
            Generic::System if mac => FIRST,
            Generic::Mono if mac => FIRST_MONO,
            Generic::Serif if mac => FIRST_SERIF,
            Generic::Rounded if mac => FIRST_ROUNDED,
            Generic::System => phone::FIRST,
            Generic::Mono => phone::FIRST_MONO,
            Generic::Serif => phone::FIRST_SERIF,
            Generic::Rounded => phone::FIRST_ROUNDED,
        },
        match c as u32 {
            // Telephones and an envelope are better elsewhere.
            0x2706 | 0x2707 | 0x2709 => &[],
            0x2700..=0x27BF => DINGBATS,
            0x2200..=0x22EE | 0x22F0..=0x22FF | 0x27C0..=0x27EF | 0x2980..=0x2AFF => MATH,
            _ => &[],
        },
        if urdu { URDU } else { arabic },
        if urdu { arabic } else { URDU },
    ];
    let mut regions: Vec<Region> = languages.split(',').filter_map(Region::of).collect();
    // Looking at one twice does no harm.
    regions.extend(Region::ALL);
    if design == Generic::Serif && mac {
        parts.extend(regions.iter().map(|r| regional_serif(*r)));
    }
    parts.extend(regions.iter().map(|r| match r {
        // The only one that an iPhone has with serifs.
        Region::Japan if design == Generic::Serif && !mac => regional_serif(*r),
        _ => regional(*r),
    }));
    if !mac {
        parts.extend(match design {
            Generic::Rounded => [MYANMAR_ROUNDED, THAI, phone::ARMENIAN_ROUNDED],
            _ => [MYANMAR, THAI, phone::ARMENIAN],
        });
        parts.extend([INDIC, SOUTHERN, phone::LAST]);
        return parts.into_iter().flatten().collect();
    }
    parts.extend(match design {
        Generic::System => [MYANMAR, THAI, INDIC, SOUTHERN, ARMENIAN],
        Generic::Mono => [MYANMAR, THAI_MONO, INDIC, SOUTHERN, ARMENIAN_MONO],
        Generic::Serif => [MYANMAR_SERIF, THAI, INDIC, SOUTHERN_SERIF, ARMENIAN],
        Generic::Rounded => [MYANMAR_ROUNDED, THAI, INDIC, SOUTHERN, ARMENIAN_ROUNDED],
    });
    parts.push(LAST);
    parts.into_iter().flatten().collect()
}

/// Languages that write some signs with a font of their own, even if San Francisco has them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Signs {
    /// Every sign that San Francisco has is from there.
    Plain,
    Arabic,
    Simplified,
    Traditional,
    Japanese,
}

impl Signs {
    /// Only the first language of the user counts. The rounded font leaves less to others.
    pub fn of(languages: &str, rounded: bool) -> Self {
        let first = languages.split(',').next().unwrap_or("");
        if cfg!(not(target_vendor = "apple")) {
            return Self::Plain;
        }
        match Region::of(first).filter(|_| !rounded) {
            Some(Region::Japan) => Self::Japanese,
            Some(Region::China) => Self::Simplified,
            Some(Region::Taiwan | Region::HongKong | Region::Macao) => Self::Traditional,
            _ if ["ar", "fa", "ckb", "ug", "ps", "sd"]
                .iter()
                .any(|l| language_is(first, l))
                || first.contains("-Arab") =>
            {
                Self::Arabic
            }
            _ => Self::Plain,
        }
    }

    /// The font of the language has the character.
    pub const fn have(self, c: char) -> bool {
        let chinese = matches!(
            c as u32,
            0x5B | 0x5D | 0xB7 | 0x201A | 0x2460..=0x2468 | 0x24EA | 0x2776..=0x277E
        );
        match self {
            Self::Plain => false,
            Self::Arabic => matches!(
                c as u32,
                0x22 | 0x27..=0x29 | 0xB0 | 0x2018..=0x2019 | 0x201C..=0x201D
            ),
            Self::Japanese => chinese,
            Self::Traditional => chinese || matches!(c as u32, 0x278A..=0x2792),
            Self::Simplified => chinese || matches!(c as u32, 0x201C..=0x201E | 0x278A..=0x2792),
        }
    }

    /// The fonts with these characters, for the languages that the signs are from.
    pub fn fonts(self, languages: &str) -> List {
        match self {
            Self::Plain => &[],
            Self::Arabic => ARABIC,
            _ => {
                let first = languages.split(',').next().and_then(Region::of);
                // Without the main font of Chinese, which has these characters too.
                match regional(first.unwrap_or(Region::China)) {
                    [_, symbols @ ..] if self != Self::Japanese => symbols,
                    list => list,
                }
            }
        }
    }
}
