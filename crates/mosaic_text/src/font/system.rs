//! Where each platform keeps its fonts, and which of them are good for what.

use super::Generic;
use crate::unicode::Script;
use std::path::{Path, PathBuf};

/// A family that may be installed. File names say which files to look at first, so that finding a common font
/// doesn't mean reading every font on the machine; without any, the family's own name is a good guess.
pub(crate) struct Candidate {
    pub family: &'static str,
    /// Beginnings of file names, in lower case with only letters and digits.
    pub files: &'static [&'static str],
}

const fn family(family: &'static str) -> Candidate {
    Candidate { family, files: &[] }
}

const fn files(family: &'static str, files: &'static [&'static str]) -> Candidate {
    Candidate { family, files }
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
    &[files("Apple Color Emoji", &["applecoloremoji"])]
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

/// Families for a script that the chosen font doesn't have, best first. Scripts not listed here are found by
/// looking through all installed fonts. `locale` decides between the regional forms of Chinese characters.
pub(crate) fn for_script(script: Script, locale: &str) -> &'static [Candidate] {
    let tag = &script.tag();
    let han = match tag {
        b"Hani" => Region::of(locale),
        b"Hira" | b"Kana" => Region::Japan,
        b"Hang" => Region::Korea,
        b"Bopo" => Region::Taiwan,
        _ => return other_script(tag),
    };
    if cfg!(target_vendor = "apple") {
        match han {
            Region::China => {
                const {
                    &[
                        files("PingFang SC", &["pingfang"]),
                        files("Hiragino Sans GB", &["hiraginosansgb"]),
                        files("Heiti SC", &["stheiti"]),
                    ]
                }
            }
            Region::Taiwan => {
                const {
                    &[
                        files("PingFang TC", &["pingfang"]),
                        files("Heiti TC", &["stheiti"]),
                    ]
                }
            }
            Region::HongKong => {
                const {
                    &[
                        files("PingFang HK", &["pingfang"]),
                        files("Heiti TC", &["stheiti"]),
                    ]
                }
            }
            Region::Japan => {
                const {
                    &[
                        family("Hiragino Sans"),
                        files("Hiragino Kaku Gothic ProN", &["hiragino"]),
                    ]
                }
            }
            Region::Korea => const { &[family("Apple SD Gothic Neo")] },
        }
    } else if cfg!(windows) {
        match han {
            Region::China => {
                const {
                    &[
                        files("Microsoft YaHei UI", &["msyh"]),
                        files("SimSun", &["simsun"]),
                    ]
                }
            }
            Region::Taiwan | Region::HongKong => {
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
            Region::HongKong => {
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
    if cfg!(target_vendor = "apple") {
        match tag {
            b"Arab" => const { &[files(".SF Arabic", &["sfarabic"]), family("Geeza Pro")] },
            b"Hebr" => const { &[files(".SF Hebrew", &["sfhebrew"]), family("Arial Hebrew")] },
            b"Thai" => const { &[family("Thonburi")] },
            b"Deva" => {
                const {
                    &[
                        family("Kohinoor Devanagari"),
                        family("Devanagari Sangam MN"),
                    ]
                }
            }
            b"Beng" => const { &[family("Kohinoor Bangla")] },
            b"Telu" => const { &[family("Kohinoor Telugu")] },
            b"Gujr" => const { &[family("Kohinoor Gujarati")] },
            b"Zyyy" => const { &[family("Apple Symbols")] },
            _ => &[],
        }
    } else if cfg!(windows) {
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
    Japan,
    Korea,
}

impl Region {
    /// Of a locale such as `zh-Hant-HK` or `ja`.
    pub fn of(locale: &str) -> Self {
        let mut parts = locale.split(['-', '_']);
        let is = |part: &str, name: &str| part.eq_ignore_ascii_case(name);
        match parts.next().unwrap_or("") {
            p if is(p, "ja") => return Self::Japan,
            p if is(p, "ko") => return Self::Korea,
            p if is(p, "yue") => return Self::HongKong,
            p if !is(p, "zh") => return Self::China,
            _ => {}
        }
        let mut region = Self::China;
        for part in parts {
            if is(part, "HK") || is(part, "MO") {
                return Self::HongKong;
            }
            if is(part, "TW") || is(part, "Hant") {
                region = Self::Taiwan;
            }
        }
        region
    }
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
        add("/Network/Library/Fonts".into());
    } else if cfg!(target_vendor = "apple") {
        add("/System/Library/Fonts".into());
        add("/System/Library/PrivateFrameworks/FontServices.framework".into());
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
    for dir in directories {
        let first = out.len();
        walk(dir, 0, &mut out);
        out[first..].sort_unstable();
    }
    out
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    // Directory links can form a loop.
    if depth > 8 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if ["ttf", "otf", "ttc", "otc"]
            .iter()
            .any(|e| extension.eq_ignore_ascii_case(e))
        {
            out.push(path);
        } else if entry.file_type().is_ok_and(|t| t.is_dir())
            || entry.file_type().is_ok_and(|t| t.is_symlink()) && path.is_dir()
        {
            walk(&path, depth + 1, out);
        }
    }
}

/// Reduces a family or file name to lower-case letters and digits.
pub(crate) fn squash(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// True when a file name looks like it holds the family: `DejaVuSans-Bold.ttf` for `dejavusans`, but
/// `NotoSansArabic-Regular.ttf` not for `notosans`.
pub(crate) fn file_matches(path: &Path, family: &str) -> bool {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let base = stem.split(['-', '[', '_']).next().unwrap_or("");
    !family.is_empty() && (squash(base) == family || squash(stem) == family)
}

/// True when a file name starts with one of a candidate's prefixes.
pub(crate) fn file_starts(path: &Path, prefixes: &[&str]) -> bool {
    let stem = squash(path.file_stem().and_then(|s| s.to_str()).unwrap_or(""));
    prefixes.iter().any(|p| stem.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regions() {
        assert_eq!(Region::of("ja-JP"), Region::Japan);
        assert_eq!(Region::of("zh"), Region::China);
        assert_eq!(Region::of("zh-Hant"), Region::Taiwan);
        assert_eq!(Region::of("zh_TW"), Region::Taiwan);
        assert_eq!(Region::of("zh-Hant-HK"), Region::HongKong);
        assert_eq!(Region::of("en"), Region::China);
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
    }
}
