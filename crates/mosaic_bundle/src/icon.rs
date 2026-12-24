//! The icon of an app in the sizes and formats of all systems.

use crate::Error;
use mosaic_image::{Format, Options, Pixels, decode, encode_png, left_out, probe, resample};

/// An icon that can be drawn in every size.
pub(crate) struct Icon<'a> {
    source: &'a [u8],
    /// For PNG: all of its pixels. Drawings are drawn again for each size.
    pixels: Option<Pixels>,
    background: Option<[u8; 3]>,
}

fn wrong(error: mosaic_image::Error) -> Error {
    Error::invalid("icon", format!("can't be used: {error}"))
}

impl<'a> Icon<'a> {
    pub fn new(app: &'a crate::App) -> Result<Option<Icon<'a>>, Error> {
        let Some(source) = app.icon.as_deref() else {
            return Ok(None);
        };
        let info = match probe(source) {
            Some(info) if matches!(info.format, Format::Svg | Format::Png) => info,
            _ if source.starts_with(b"\x89PNG") => {
                return Err(Error::invalid("icon", "is a damaged PNG"));
            }
            _ => return Err(Error::invalid("icon", "is neither SVG nor PNG")),
        };
        if info.width != info.height {
            let why = format!("has to be square, but is {} x {}", info.width, info.height);
            return Err(Error::invalid("icon", why));
        }
        if info.format == Format::Svg
            && let Some(name) = left_out(source).map_err(wrong)?.first()
        {
            let why = format!(
                "has <{name}>, which isn't drawn here. Turn it into paths, or give a PNG with 1024 x 1024 pixels"
            );
            return Err(Error::invalid("icon", why));
        }
        let pixels = match info.format {
            Format::Svg => None,
            _ => Some(decode(source, Options::default()).map_err(wrong)?),
        };
        let icon = Icon {
            source,
            pixels,
            background: app.icon_background,
        };
        if icon
            .draw(48)?
            .data
            .as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[3] == 0)
        {
            return Err(Error::invalid("icon", "has nothing in it that can be seen"));
        }
        Ok(Some(icon))
    }

    /// What isn't an error and may still look wrong.
    pub fn warnings(&self) -> Vec<String> {
        if let Some(Pixels { width, .. }) = self.pixels.as_ref().filter(|p| p.width < 512) {
            return vec![format!(
                "The icon has {width} x {width} pixels and is blurred in larger sizes. 1024 x 1024 are enough for all"
            )];
        }
        let text = String::from_utf8_lossy(self.source);
        let mut names = vec!["filter", "pattern", "marker"];
        names.retain(|n| self.pixels.is_none() && text.contains(&format!("<{n}")));
        let warning =
            |n| format!("The icon has a <{n}>, which isn't drawn here, so look at the result");
        names.into_iter().map(warning).collect()
    }

    /// The source, if it is a drawing.
    pub fn svg(&self) -> Option<&[u8]> {
        self.pixels.is_none().then_some(self.source)
    }

    /// The icon with this many pixels in each direction.
    pub fn draw(&self, size: u32) -> Result<Pixels, Error> {
        match &self.pixels {
            Some(pixels) => resample(pixels, size, size),
            None => {
                let options = Options {
                    target: Some((size, size)),
                    ..Options::default()
                };
                decode(self.source, options)
            }
        }
        .map_err(wrong)
    }

    pub fn png(&self, size: u32) -> Result<Vec<u8>, Error> {
        encode_png(&self.draw(size)?).map_err(wrong)
    }

    /// Without transparent places, for iOS.
    pub fn opaque_png(&self, size: u32) -> Result<Vec<u8>, Error> {
        let mut pixels = self.draw(size)?;
        let [r, g, b] = self.background()?;
        for p in pixels.data.as_chunks_mut::<4>().0 {
            let clear = 255 - u32::from(p[3]);
            for (c, back) in p.iter_mut().zip([r, g, b, 255]) {
                *c = (u32::from(*c) + (u32::from(back) * clear + 127) / 255).min(255) as u8;
            }
        }
        encode_png(&pixels).map_err(wrong)
    }

    /// What Android moves in front of the background: 108 units, of which every phone shows another part of the 72 in the middle.
    pub fn foreground_png(&self, size: u32) -> Result<Vec<u8>, Error> {
        // A picture without transparent places fills what can be seen. A shape has to fit into the circle of 66 that is always seen.
        let inner = match self.draw(48)?.is_opaque() {
            true => size * 72 / 108,
            false => size * 54 / 108,
        };
        let picture = self.draw(inner)?;
        let mut all = Pixels {
            width: size,
            height: size,
            data: vec![0; (size * size * 4) as usize],
        };
        let (wide, start) = (inner as usize * 4, (size - inner) as usize / 2);
        for (i, row) in picture.data.chunks_exact(wide).enumerate() {
            let at = ((start + i) * size as usize + start) * 4;
            all.data[at..at + wide].copy_from_slice(row);
        }
        encode_png(&all).map_err(wrong)
    }

    /// What is behind the icon where it is transparent.
    pub fn background(&self) -> Result<[u8; 3], Error> {
        if let Some(color) = self.background {
            return Ok(color);
        }
        let small = self.draw(48)?;
        Ok(match small.data[..4] {
            [r, g, b, 255] => [r, g, b],
            _ => [255; 3],
        })
    }

    /// For macOS. Sizes that differ only in the number of points for which they are meant are there once.
    pub fn icns(&self) -> Result<Vec<u8>, Error> {
        let mut parts = Vec::new();
        for (name, size) in [(b"ic04", 16), (b"ic05", 32)] {
            parts.push((name, argb(&self.draw(size)?)));
        }
        for (name, size) in [
            (b"ic11", 32),
            (b"ic12", 64),
            (b"ic07", 128),
            (b"ic08", 256),
            (b"ic09", 512),
            (b"ic10", 1024),
        ] {
            parts.push((name, self.png(size)?));
        }
        let size = parts.iter().map(|p| p.1.len() + 8).sum::<usize>() + 8;
        let mut out = b"icns".to_vec();
        out.extend((size as u32).to_be_bytes());
        for (name, data) in parts {
            out.extend(name);
            out.extend((data.len() as u32 + 8).to_be_bytes());
            out.extend(data);
        }
        Ok(out)
    }

    /// For Windows: sizes, each with its picture as an `.ico` file and a program have it. The small ones are bitmaps, because not
    /// everything reads PNG there.
    pub fn windows(&self) -> Result<Vec<(u32, Vec<u8>)>, Error> {
        let mut all = Vec::new();
        for size in [16, 20, 24, 32, 40, 48] {
            all.push((size, bitmap(&self.draw(size)?)));
        }
        all.push((256, self.png(256)?));
        Ok(all)
    }
}

/// The directory in front of the pictures of an `.ico` file. In a program, each entry ends with the number of its picture instead of an offset.
pub(crate) fn directory(pictures: &[(u32, Vec<u8>)], numbers: Option<&[u16]>) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0];
    out.extend((pictures.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * pictures.len() as u32;
    for (i, (size, data)) in pictures.iter().enumerate() {
        // 256 is written as 0. No palette, one plane, 32 bits.
        out.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((data.len() as u32).to_le_bytes());
        match numbers {
            Some(numbers) => out.extend(numbers[i].to_le_bytes()),
            None => out.extend(offset.to_le_bytes()),
        }
        offset += data.len() as u32;
    }
    out
}

pub(crate) fn ico(pictures: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut out = directory(pictures, None);
    pictures.iter().for_each(|(_, data)| out.extend(data));
    out
}

fn straight(p: [u8; 4]) -> [u8; 4] {
    let a = u32::from(p[3]);
    let one = |c: u8| match a {
        0 => 0,
        _ => ((u32::from(c) * 255 + a / 2) / a).min(255) as u8,
    };
    [one(p[0]), one(p[1]), one(p[2]), p[3]]
}

/// A Windows bitmap without its file header, from bottom to top, followed by one bit for each pixel that says whether it is transparent.
fn bitmap(pixels: &Pixels) -> Vec<u8> {
    let size = pixels.width;
    let mut out = Vec::new();
    // The height counts both pictures.
    for v in [40, size, size * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    let mut mask = Vec::new();
    for row in pixels.data.chunks_exact(size as usize * 4).rev() {
        let row = row.as_chunks::<4>().0;
        for p in row {
            let [r, g, b, a] = straight(*p);
            out.extend([b, g, r, a]);
        }
        let mut bits = vec![0u8; size.div_ceil(32) as usize * 4];
        for (i, _) in row.iter().enumerate().filter(|(_, p)| p[3] == 0) {
            bits[i / 8] |= 0x80 >> (i % 8);
        }
        mask.extend(bits);
    }
    out.extend(mask);
    out
}

/// Apple's format for the two smallest sizes, which doesn't work with PNG everywhere: channels one after the other, with repeated bytes made
/// short.
fn argb(pixels: &Pixels) -> Vec<u8> {
    let colors: Vec<[u8; 4]> = pixels
        .data
        .as_chunks()
        .0
        .iter()
        .map(|p| straight(*p))
        .collect();
    let mut out = b"ARGB".to_vec();
    for channel in [3, 0, 1, 2] {
        let bytes: Vec<u8> = colors.iter().map(|c| c[channel]).collect();
        let run = |at: usize| {
            let same = bytes[at..].iter().take_while(|b| **b == bytes[at]);
            same.count().min(130)
        };
        let mut at = 0;
        while at < bytes.len() {
            let n = run(at);
            if n >= 3 {
                out.extend([(n + 125) as u8, bytes[at]]);
                at += n;
                continue;
            }
            let start = at;
            while at < bytes.len() && at - start < 128 && run(at) < 3 {
                at += 1;
            }
            out.push((at - start - 1) as u8);
            out.extend(&bytes[start..at]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::App;

    pub(crate) const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><circle cx="5" cy="5" r="5" fill="#f00"/></svg>"##;

    fn app(icon: &str) -> App {
        App {
            icon: Some(icon.into()),
            ..App::new("A", "a.b", "1")
        }
    }

    #[test]
    fn a_drawing_is_drawn_in_every_size() {
        let app = app(SVG);
        let icon = Icon::new(&app).unwrap().unwrap();
        let small = icon.draw(16).unwrap();
        assert_eq!((small.width, small.data[3]), (16, 0));
        assert_eq!(small.data[(8 * 16 + 8) * 4..][..4], [255, 0, 0, 255]);
        assert_eq!(icon.background().unwrap(), [255; 3]);
        let flat = decode(&icon.opaque_png(64).unwrap(), Options::default()).unwrap();
        assert!(flat.is_opaque());
        let front = decode(&icon.foreground_png(108).unwrap(), Options::default()).unwrap();
        let alpha = |x: usize, y: usize| front.data[(y * 108 + x) * 4 + 3];
        assert_eq!((alpha(54, 54), alpha(54, 26), alpha(54, 28)), (255, 0, 255));
    }

    #[test]
    fn files_say_their_sizes() {
        let app = app(SVG);
        let icon = Icon::new(&app).unwrap().unwrap();
        let icns = icon.icns().unwrap();
        assert_eq!(&icns[4..8], (icns.len() as u32).to_be_bytes());
        let ico = ico(&icon.windows().unwrap());
        assert_eq!(probe(&ico[ico.len() - 256..]), None);
        let last = 6 + 16 * 6;
        let word = |at| crate::program::u32_at(&ico, at).unwrap() as usize;
        assert_eq!(word(last + 8) + word(last + 12), ico.len());
        assert_eq!(&ico[word(last + 12)..][..4], b"\x89PNG");
    }

    #[test]
    fn short_runs_can_be_undone() {
        let pixels = Pixels {
            width: 16,
            height: 16,
            data: (0..256u32)
                .flat_map(|i| [(i % 7) as u8, (i / 60) as u8, 9, 255])
                .collect(),
        };
        let packed = argb(&pixels);
        let (mut at, mut out) = (4, Vec::new());
        while at < packed.len() {
            let n = usize::from(packed[at]);
            if n >= 128 {
                out.extend(vec![packed[at + 1]; n - 125]);
                at += 2;
            } else {
                out.extend(&packed[at + 1..at + n + 2]);
                at += n + 2;
            }
        }
        assert_eq!(out.len(), 1024);
        assert!(out[..256].iter().all(|a| *a == 255));
        assert!((0..256).all(|i| out[256 + i] == (i % 7) as u8 && out[768 + i] == 9));
    }

    #[test]
    fn what_may_look_wrong_is_a_warning() {
        let warnings = |icon: &[u8]| {
            let app = App {
                icon: Some(icon.to_vec()),
                ..app("")
            };
            Icon::new(&app).unwrap().unwrap().warnings()
        };
        assert!(warnings(SVG.as_bytes()).is_empty());
        let shadow = SVG.replace("<circle", r#"<filter id="a"/><circle filter="url(#a)""#);
        assert!(warnings(shadow.as_bytes())[0].contains("<filter>"));
        let source = app(SVG);
        let icon = Icon::new(&source).unwrap().unwrap();
        assert!(warnings(&icon.png(512).unwrap()).is_empty());
        assert!(warnings(&icon.png(511).unwrap())[0].contains("511 x 511"));
    }

    #[test]
    fn what_would_be_missing_is_an_error() {
        let make = |inside: &str| {
            let icon = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8">{inside}</svg>"#
            );
            Icon::new(&app(&icon))
                .map(|_| ())
                .map_err(|e| e.to_string())
        };
        let square = r#"<rect width="8" height="8"/>"#;
        for (inside, name) in [
            ("<text>A</text>", "<text>"),
            (r#"<image href="data:image/png;base64,AA"/>"#, "<image>"),
            (r#"<use href="a.svg#b"/>"#, "<use>"),
            ("<foreignObject/>", "<foreignObject>"),
        ] {
            for inside in [inside.to_owned(), square.to_owned() + inside] {
                let why = make(&inside).unwrap_err();
                assert!(why.contains(name), "{why}");
            }
        }
        assert!(make("").unwrap_err().contains("nothing"));
        let unused = "<title>A</title><metadata/><defs><text>A</text></defs>";
        make(&(square.to_owned() + unused)).unwrap();

        let empty = Pixels {
            width: 64,
            height: 64,
            data: vec![0; 64 * 64 * 4],
        };
        let png = encode_png(&empty).unwrap();
        for (png, why) in [(&png[..], "nothing"), (&png[..12], "damaged")] {
            let app = App {
                icon: Some(png.to_vec()),
                ..app("")
            };
            let error = Icon::new(&app).err().unwrap().to_string();
            assert!(error.contains(why), "{error}");
        }
        let logo = include_str!("../../../branding/logo.svg");
        assert!(Icon::new(&app(logo)).unwrap().is_some());
    }

    #[test]
    fn what_is_no_square_picture_is_refused() {
        for icon in [
            "",
            "GIF89a",
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 20"/>"#,
        ] {
            assert!(matches!(
                Icon::new(&app(icon)),
                Err(Error::Invalid { field: "icon", .. })
            ));
        }
    }
}
