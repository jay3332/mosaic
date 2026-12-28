//! Where each platform keeps its fonts, and which of them are good for what.

use super::{Generic, cascade};
use crate::unicode::Props;
use std::path::{Path, PathBuf};

/// A family that may be installed. File names say which files to look at first, so that finding a common font
/// doesn't mean reading every font on the machine; without any, the family's own name is a good guess.
pub(crate) struct Candidate {
    pub family: &'static str,
    /// Beginnings of file names, in lower case with only letters and digits.
    pub files: &'static [&'static str],
    /// Scripts to look for here before the families that are better.
    pub scripts: &'static [&'static [u8; 4]],
}

const fn family(family: &'static str) -> Candidate {
    files(family, &[])
}

const fn files(family: &'static str, files: &'static [&'static str]) -> Candidate {
    Candidate {
        family,
        files,
        scripts: &[],
    }
}

/// Families for a generic name, best first.
pub(crate) const fn generic(which: Generic) -> &'static [Candidate] {
    if cfg!(target_vendor = "apple") {
        match which {
            Generic::System => {
                const {
                    &[
                        files(".SF NS", &["sfns"]),
                        files(".SF UI", &["sfui"]),
                        files("System Font", &["sfns", "sfui"]),
                        files("Helvetica Neue", &["helveticaneue"]),
                        files("Helvetica", &["helvetica"]),
                    ]
                }
            }
            Generic::Mono => {
                const {
                    &[
                        files(".SF NS Mono", &["sfnsmono"]),
                        files(".SF UI Mono", &["sfuimono"]),
                        files("Menlo", &["menlo"]),
                        files("Courier New", &["couriernew"]),
                    ]
                }
            }
            Generic::Serif => {
                const {
                    &[
                        files(".New York", &["newyork"]),
                        files("New York", &["newyork"]),
                        files("Times New Roman", &["timesnewroman"]),
                        files("Times", &["times"]),
                    ]
                }
            }
            Generic::Rounded => {
                const {
                    &[
                        files(".SF NS Rounded", &["sfnsrounded"]),
                        files(".SF UI Rounded", &["sfuirounded"]),
                        files("Arial Rounded MT Bold", &["arialrounded"]),
                    ]
                }
            }
        }
    } else if cfg!(windows) {
        match which {
            Generic::System => {
                const {
                    &[
                        files("Segoe UI Variable", &["seguivar"]),
                        files("Segoe UI", &["segoeui", "segui"]),
                        files("Tahoma", &["tahoma"]),
                        files("Arial", &["arial"]),
                    ]
                }
            }
            Generic::Mono => {
                const {
                    &[
                        files("Cascadia Mono", &["cascadiamono"]),
                        files("Consolas", &["consola"]),
                        files("Courier New", &["cour"]),
                    ]
                }
            }
            Generic::Serif => {
                const {
                    &[
                        files("Georgia", &["georgia"]),
                        files("Cambria", &["cambria"]),
                        files("Times New Roman", &["times"]),
                    ]
                }
            }
            Generic::Rounded => const { &[files("Segoe UI Variable", &["seguivar"])] },
        }
    } else if cfg!(target_os = "android") {
        match which {
            Generic::System => {
                const { &[family("Roboto"), family("Droid Sans"), family("Noto Sans")] }
            }
            Generic::Mono => {
                const {
                    &[
                        family("Roboto Mono"),
                        family("Droid Sans Mono"),
                        family("Cutive Mono"),
                    ]
                }
            }
            Generic::Serif => const { &[family("Noto Serif"), family("Droid Serif")] },
            Generic::Rounded => const { &[family("Nunito"), family("Roboto")] },
        }
    } else {
        match which {
            Generic::System => {
                const {
                    &[
                        family("Adwaita Sans"),
                        family("Cantarell"),
                        family("Ubuntu Sans"),
                        family("Ubuntu"),
                        family("Inter"),
                        family("Noto Sans"),
                        family("Roboto"),
                        family("Open Sans"),
                        family("DejaVu Sans"),
                        family("Liberation Sans"),
                        family("FreeSans"),
                    ]
                }
            }
            Generic::Mono => {
                const {
                    &[
                        family("Adwaita Mono"),
                        family("JetBrains Mono"),
                        family("Ubuntu Sans Mono"),
                        family("Ubuntu Mono"),
                        family("Source Code Pro"),
                        family("Noto Sans Mono"),
                        family("DejaVu Sans Mono"),
                        family("Liberation Mono"),
                        family("FreeMono"),
                    ]
                }
            }
            Generic::Serif => {
                const {
                    &[
                        family("Noto Serif"),
                        family("Source Serif 4"),
                        family("DejaVu Serif"),
                        family("Liberation Serif"),
                        family("FreeSerif"),
                    ]
                }
            }
            Generic::Rounded => {
                const {
                    &[
                        family("Nunito"),
                        family("Quicksand"),
                        family("Varela Round"),
                        family("Comfortaa"),
                    ]
                }
            }
        }
    }
}

/// Families with color emoji.
pub(crate) const EMOJI: &[Candidate] = if cfg!(target_vendor = "apple") {
    &[
        files(".Apple Color Emoji UI", &["applecoloremoji"]),
        files("Apple Color Emoji", &["applecoloremoji"]),
    ]
} else if cfg!(windows) {
    &[files("Segoe UI Emoji", &["seguiemj"])]
} else {
    &[
        family("Noto Color Emoji"),
        family("Twemoji"),
        family("Twitter Color Emoji"),
        family("JoyPixels"),
        family("OpenMoji Color"),
    ]
};

/// Families for a character that the font of the text doesn't have, best first. More may be found by looking
/// through all installed fonts. `languages` are those of the user, separated by commas. They decide between the regional
/// forms of Chinese characters. `design` is the family of the text.
pub(crate) fn for_character(c: char, design: Generic, languages: &str) -> Vec<&'static Candidate> {
    let tag = &Props::of(c).script().tag();
    if cfg!(target_vendor = "apple") {
        // The signs of Arabic belong to several scripts, but not to other fonts.
        let tag = match c {
            '\u{600}'..='\u{6FF}' => b"Arab",
            _ => tag,
        };
        let all = cascade::cascade(c, design, languages);
        let main = all.iter().filter(|c| c.scripts.contains(&tag));
        return main.chain(&all).copied().collect();
    }
    let region = match tag {
        b"Hani" => languages.split(',').find_map(Region::of),
        b"Hira" | b"Kana" => Some(Region::Japan),
        b"Hang" => Some(Region::Korea),
        b"Bopo" => Some(Region::Taiwan),
        _ => return other_script(tag).iter().collect(),
    };
    regional(region.unwrap_or(Region::China)).iter().collect()
}

const fn regional(han: Region) -> &'static [Candidate] {
    if cfg!(windows) {
        match han {
            Region::China => {
                const {
                    &[
                        files("Microsoft YaHei UI", &["msyh"]),
                        files("SimSun", &["simsun"]),
                    ]
                }
            }
            Region::Taiwan | Region::HongKong | Region::Macao => {
                const {
                    &[
                        files("Microsoft JhengHei UI", &["msjh"]),
                        files("MingLiU", &["mingliu"]),
                    ]
                }
            }
            Region::Japan => {
                const {
                    &[
                        files("Yu Gothic UI", &["yugoth"]),
                        files("Meiryo UI", &["meiryo"]),
                        files("MS UI Gothic", &["msgothic"]),
                    ]
                }
            }
            Region::Korea => const { &[files("Malgun Gothic", &["malgun"])] },
        }
    } else {
        match han {
            Region::China => {
                const {
                    &[
                        files("Noto Sans CJK SC", &["notosanscjk"]),
                        family("Noto Sans SC"),
                        files("Source Han Sans SC", &["sourcehansans"]),
                        files("WenQuanYi Micro Hei", &["wqymicrohei"]),
                        files("WenQuanYi Zen Hei", &["wqyzenhei"]),
                    ]
                }
            }
            Region::Taiwan => {
                const {
                    &[
                        files("Noto Sans CJK TC", &["notosanscjk"]),
                        family("Noto Sans TC"),
                        files("Source Han Sans TC", &["sourcehansans"]),
                        files("WenQuanYi Micro Hei", &["wqymicrohei"]),
                        files("WenQuanYi Zen Hei", &["wqyzenhei"]),
                    ]
                }
            }
            Region::HongKong | Region::Macao => {
                const {
                    &[
                        files("Noto Sans CJK HK", &["notosanscjk"]),
                        files("Noto Sans CJK TC", &["notosanscjk"]),
                        family("Noto Sans HK"),
                        files("WenQuanYi Zen Hei", &["wqyzenhei"]),
                    ]
                }
            }
            Region::Japan => {
                const {
                    &[
                        files("Noto Sans CJK JP", &["notosanscjk"]),
                        family("Noto Sans JP"),
                        files("Source Han Sans", &["sourcehansans"]),
                        files("IPAexGothic", &["ipaexg"]),
                        files("IPAPGothic", &["ipagp"]),
                        files("IPAGothic", &["ipag"]),
                    ]
                }
            }
            Region::Korea => {
                const {
                    &[
                        files("Noto Sans CJK KR", &["notosanscjk"]),
                        family("Noto Sans KR"),
                        files("Source Han Sans K", &["sourcehansans"]),
                        family("NanumGothic"),
                    ]
                }
            }
        }
    }
}

const fn other_script(tag: &[u8; 4]) -> &'static [Candidate] {
    if cfg!(windows) {
        match tag {
            b"Arab" | b"Hebr" | b"Armn" | b"Geor" | b"Copt" | b"Lisu" => {
                const { &[files("Segoe UI", &["segoeui", "segui"])] }
            }
            b"Thai" | b"Laoo" | b"Khmr" => {
                const { &[files("Leelawadee UI", &["leelaw", "leelui"])] }
            }
            b"Deva" | b"Beng" | b"Guru" | b"Gujr" | b"Orya" | b"Taml" | b"Telu" | b"Knda"
            | b"Mlym" | b"Sinh" => const { &[files("Nirmala UI", &["nirmala"])] },
            b"Ethi" | b"Nkoo" | b"Tfng" | b"Vaii" => const { &[files("Ebrima", &["ebrima"])] },
            b"Zyyy" => const { &[files("Segoe UI Symbol", &["seguisym"])] },
            _ => &[],
        }
    } else {
        match tag {
            b"Arab" => {
                const {
                    &[
                        family("Noto Sans Arabic"),
                        family("Noto Naskh Arabic"),
                        family("DejaVu Sans"),
                    ]
                }
            }
            b"Hebr" => const { &[family("Noto Sans Hebrew"), family("DejaVu Sans")] },
            b"Thai" => const { &[family("Noto Sans Thai"), family("Loma")] },
            b"Deva" => const { &[family("Noto Sans Devanagari"), family("Lohit Devanagari")] },
            b"Zyyy" => {
                const {
                    &[
                        family("Noto Sans Symbols"),
                        family("Noto Sans Symbols 2"),
                        family("DejaVu Sans"),
                    ]
                }
            }
            _ => &[],
        }
    }
}

/// Finds file names for a family that an app asks for by name, if we know any.
pub(crate) fn hint(family: &str) -> Option<&'static Candidate> {
    Generic::ALL
        .into_iter()
        .flat_map(generic)
        .chain(EMOJI)
        .find(|c| !c.files.is_empty() && c.family.eq_ignore_ascii_case(family))
}

/// Regional forms of Chinese characters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Region {
    China,
    Taiwan,
    HongKong,
    Macao,
    Japan,
    Korea,
}

impl Region {
    /// In the order in which they are tried when the user's languages don't say more.
    pub const ALL: [Self; 6] = [
        Self::China,
        Self::Taiwan,
        Self::HongKong,
        Self::Macao,
        Self::Japan,
        Self::Korea,
    ];

    /// Of a language that is written with them, such as `zh-Hant-HK` or `ja`.
    pub fn of(language: &str) -> Option<Self> {
        if language_is(language, "ja") {
            return Some(Self::Japan);
        }
        if language_is(language, "ko") {
            return Some(Self::Korea);
        }
        let has = |part: &str| {
            let mut parts = language.trim().split(['-', '_']);
            parts.any(|p| p.eq_ignore_ascii_case(part))
        };
        if !language_is(language, "zh") && !language_is(language, "yue") {
            None
        } else if has("MO") {
            Some(Self::Macao)
        } else if has("HK") || has("yue") {
            Some(Self::HongKong)
        } else if has("TW") || has("Hant") {
            Some(Self::Taiwan)
        } else {
            Some(Self::China)
        }
    }
}

/// True for `zh-Hant-TW` and `zh`.
pub(crate) fn language_is(language: &str, code: &str) -> bool {
    let first = language.trim().split(['-', '_']).next();
    first.is_some_and(|p| p.eq_ignore_ascii_case(code))
}

/// Where the files of the system are. Programs in the simulator of an iPhone find those of the Mac under `/`.
fn root() -> PathBuf {
    let simulated = if cfg!(target_abi = "sim") {
        std::env::var_os("IPHONE_SIMULATOR_ROOT")
    } else {
        None
    };
    simulated.map_or_else(|| "/".into(), PathBuf::from)
}

/// Directories that hold fonts, in the order they are searched.
pub(crate) fn directories() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| {
        if !out.contains(&p) {
            out.push(p);
        }
    };
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if cfg!(target_os = "macos") {
        if let Some(home) = var("HOME") {
            add(home.join("Library/Fonts"));
        }
        add("/Library/Fonts".into());
        add("/System/Library/Fonts".into());
        // The fonts for Chinese.
        add("/System/Library/PrivateFrameworks/FontServices.framework/Resources/Reserved".into());
        add("/Network/Library/Fonts".into());
    } else if cfg!(target_vendor = "apple") {
        add(root().join("System/Library/Fonts"));
        add(root().join("System/Library/PrivateFrameworks/FontServices.framework"));
    } else if cfg!(windows) {
        if let Some(local) = var("LOCALAPPDATA") {
            add(local.join("Microsoft/Windows/Fonts"));
        }
        let root = var("SystemRoot").unwrap_or_else(|| "C:/Windows".into());
        add(root.join("Fonts"));
    } else if cfg!(target_os = "android") {
        add("/product/fonts".into());
        add("/system/fonts".into());
        add("/data/fonts/files".into());
    } else if cfg!(unix) {
        let home = var("HOME");
        if let Some(data) =
            var("XDG_DATA_HOME").or_else(|| Some(home.as_ref()?.join(".local/share")))
        {
            add(data.join("fonts"));
        }
        if let Some(home) = home {
            add(home.join(".fonts"));
        }
        let shared = std::env::var_os("XDG_DATA_DIRS")
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        for dir in std::env::split_paths(&shared) {
            add(dir.join("fonts"));
        }
        add("/usr/local/share/fonts".into());
        add("/usr/share/fonts".into());
        // Inside a Flatpak, and on NixOS.
        add("/run/host/user-fonts".into());
        add("/run/host/fonts".into());
        add("/run/current-system/sw/share/X11/fonts".into());
    }
    out
}

/// Lists the font files below the directories, sorted so that the result is the same every time.
pub(crate) fn font_files(directories: &[PathBuf]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = Vec::new();
    for dir in directories {
        let first = out.len();
        walk(dir, 0, &mut seen, &mut out);
        out[first..].sort_unstable();
    }
    out
}

/// Which directory it is, whatever way leads to it.
#[cfg(unix)]
type Place = (u64, u64);
#[cfg(not(unix))]
type Place = PathBuf;

/// With one question to the system. `canonicalize` asks about every part of the path, and each start of a program comes through here.
#[cfg(unix)]
fn place(dir: &Path) -> Option<Place> {
    use std::os::unix::fs::MetadataExt;
    dir.metadata().ok().map(|found| (found.dev(), found.ino()))
}

#[cfg(not(unix))]
fn place(dir: &Path) -> Option<Place> {
    dir.canonicalize().ok()
}

fn walk(dir: &Path, depth: u32, seen: &mut Vec<Place>, out: &mut Vec<PathBuf>) {
    // Links lead back to where they are, and `.fonts` is often one to the other directory of the user.
    let Some(place) = place(dir) else {
        return;
    };
    if depth > 8 || seen.contains(&place) {
        return;
    }
    seen.push(place);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut inside = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = match entry.file_type() {
            // Only what a link leads to takes another question to the system.
            Ok(kind) if kind.is_symlink() => path.metadata().map(|m| m.file_type()),
            kind => kind,
        };
        let Ok(kind) = kind else { continue };
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if kind.is_dir() {
            inside.push(path);
        } else if kind.is_file()
            && ["ttf", "otf", "ttc", "otc"]
                .iter()
                .any(|e| extension.eq_ignore_ascii_case(e))
        {
            out.push(path);
        }
    }
    // Which of two ways to the same directory is taken doesn't depend on the order of the system.
    inside.sort_unstable();
    for dir in inside {
        walk(&dir, depth + 1, seen, out);
    }
}

/// The weight that Core Text looks for in other fonts than that of the text. There are only the weights with a name,
/// and none that the font of the text doesn't have.
pub(crate) fn weight(css: u16, design: Generic) -> u16 {
    let named = match css {
        ..350 => (css + 50) / 100 * 100,
        350..500 => 400,
        _ => css / 100 * 100,
    };
    match design {
        Generic::Serif => named.clamp(400, 900),
        Generic::Mono => named.clamp(300, 800),
        _ => named.clamp(100, 900),
    }
}

/// The number that Core Text has for a weight, plus 1 and times 1000.
pub(crate) fn stroke(css: u16) -> u16 {
    const NAMED: [u16; 11] = [0, 200, 400, 600, 1000, 1230, 1300, 1400, 1560, 1620, 2000];
    let at = usize::from(css / 100).min(9);
    NAMED[at] + (NAMED[at + 1] - NAMED[at]) * (css - at as u16 * 100).min(100) / 100
}

/// The weight of a font of Apple's, from its PostScript name and the number in the file. Some have the same number for
/// all of a family.
pub(crate) fn weight_by_name(postscript: &str, weight: u16) -> u16 {
    // Those of Hiragino are used for others than their number says, and call themselves bold too early.
    if let Some((family, number)) = postscript.rsplit_once("-W") {
        const USED_FOR: [u16; 10] = [100, 200, 300, 350, 400, 500, 700, 800, 900, 1000];
        let number: Option<usize> = number.parse().ok();
        return match number {
            Some(3) if family.starts_with("HiraMin") || family.contains("SansGB") => 400,
            // On an iPhone it is the closest one for both 600 and 700.
            Some(6) if family.starts_with(".HiraKaku") && !cfg!(target_os = "macos") => 650,
            Some(n) if family.starts_with(".HiraKaku") => *USED_FOR.get(n).unwrap_or(&weight),
            _ => weight,
        };
    }
    match postscript.rsplit_once('-').map_or("", |name| name.1) {
        "Light" if weight == 400 => 300,
        "Bold" => 700,
        "" if postscript == ".LucidaGrandeUI" => 400,
        "ExtraBold" if weight == 400 => 800,
        // The heavy one of the same family is used instead.
        "ExtraBold" if postscript.starts_with(".AppleSDGothicNeo") => 750,
        _ => weight,
    }
}

/// True for a font that comes with a system of Apple, which means other things with weights than CSS does, see
/// [`Setup::named`](super::Setup::named).
pub(crate) fn is_apple(path: &Path) -> bool {
    cfg!(target_vendor = "apple") && path.starts_with(root().join("System"))
}

/// From this size on, in half px, fonts are used that are drawn for large text.
pub(crate) const DISPLAY: u16 = 40;

/// Reduces a family or file name to lower-case letters and digits.
pub(crate) fn squash(name: &str) -> String {
    squashed(name).collect()
}

/// The same without a string of its own, for comparing the names of all files with one.
fn squashed(name: &str) -> impl Iterator<Item = char> {
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
}

/// True when a file name looks like it holds the family: `DejaVuSans-Bold.ttf` for `dejavusans`, but
/// `NotoSansArabic-Regular.ttf` not for `notosans`.
pub(crate) fn file_matches(path: &Path, family: &str) -> bool {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let base = stem.split(['-', '[', '_']).next().unwrap_or("");
    !family.is_empty()
        && [base, stem]
            .iter()
            .any(|name| squashed(name).eq(family.chars()))
}

/// True when a file name starts with one of a candidate's prefixes.
pub(crate) fn file_starts(path: &Path, prefixes: &[&str]) -> bool {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    prefixes
        .iter()
        .any(|p| squashed(stem).take(p.len()).eq(p.chars()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions() {
        for (language, region) in [
            ("ja-JP", Some(Region::Japan)),
            ("zh", Some(Region::China)),
            ("zh-Hant", Some(Region::Taiwan)),
            ("zh_TW", Some(Region::Taiwan)),
            ("zh-Hant-HK", Some(Region::HongKong)),
            ("yue", Some(Region::HongKong)),
            ("zh-MO", Some(Region::Macao)),
            ("en", None),
        ] {
            assert_eq!(Region::of(language), region, "{language}");
        }
    }

    #[test]
    fn file_names() {
        assert!(file_matches(
            Path::new("/a/DejaVuSans-Bold.ttf"),
            "dejavusans"
        ));
        assert!(file_matches(Path::new("Ubuntu[wdth,wght].ttf"), "ubuntu"));
        assert!(!file_matches(
            Path::new("NotoSansArabic-Regular.ttf"),
            "notosans"
        ));
        assert!(file_starts(Path::new("segoeuib.ttf"), &["segoeui"]));
        assert!(file_starts(
            Path::new("Segoe UI.ttf"),
            &["seguivar", "segoeui"]
        ));
        assert!(!file_starts(Path::new("Segoe.ttf"), &["segoeui"]));
    }
}
