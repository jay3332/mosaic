//! Comparing what is on the screen with pictures in files.

use std::io::{Error, ErrorKind, Result};
use std::path::{Component, Path};
use std::rc::Rc;

use mosaic_image::{Format, Options, Pixels, decode, decode_straight, encode_png_straight};
use mosaic_paint::{Image, Numbers, Pixmap, png};
use mosaic_scene::Picture;

use crate::value::List;

/// Something that takes time with a picture. [`work`](Self::work) does it, on any thread.
#[derive(Clone, PartialEq, Debug)]
pub enum PictureCall {
    /// Reads the pixels of a file.
    Decode {
        /// The file.
        data: Vec<u8>,
        /// Neither side of the result is longer than this.
        max_side: Option<u32>,
        /// How many pixels the file may have.
        max_pixels: u32,
    },
    /// Makes a PNG file.
    Encode {
        /// Four bytes for each pixel, not premultiplied.
        data: Vec<u8>,
        /// How many pixels are in a row.
        width: i32,
    },
}

/// What a [`PictureCall`] gives.
#[derive(Clone, PartialEq, Debug)]
pub struct Converted {
    /// How many pixels are in a row.
    pub width: u32,
    /// The pixels, or the file.
    pub data: Vec<u8>,
}

/// Why it gives nothing.
#[derive(Clone, PartialEq, Debug)]
pub enum PictureFailure {
    /// It isn't a picture of a known kind.
    Unknown,
    /// The file is damaged, or the pixels aren't whole rows.
    Broken(String),
    /// It has too many pixels, or there isn't enough memory.
    TooLarge,
}

impl PictureCall {
    /// Does it, which can take a second for a large picture.
    ///
    /// # Errors
    /// See [`PictureFailure`].
    pub fn work(self) -> std::result::Result<Converted, PictureFailure> {
        let made = match self {
            Self::Decode {
                data,
                max_side,
                max_pixels,
            } => decode_straight(&data, max_side, max_pixels.into())
                .map(|pixels| (pixels.width, pixels.data)),
            Self::Encode { data, width } => {
                let width = u32::try_from(width).unwrap_or(0);
                let rows = data.len() / 4 / width.max(1) as usize;
                let pixels = Pixels {
                    width,
                    height: u32::try_from(rows).unwrap_or(0),
                    data,
                };
                encode_png_straight(&pixels).map(|file| (width, file))
            }
        };
        match made {
            Ok((width, data)) => Ok(Converted { width, data }),
            Err(mosaic_image::Error::UnknownFormat) => Err(PictureFailure::Unknown),
            Err(mosaic_image::Error::TooLarge | mosaic_image::Error::OutOfMemory) => {
                Err(PictureFailure::TooLarge)
            }
            Err(why) => Err(PictureFailure::Broken(why.to_string())),
        }
    }
}

/// Compares a picture with `name.png` in a folder: true if all pixels are the same. If there is no such file, it is made from the picture,
/// which is right then. If the file is different, the picture is written to `name.new.png`.
///
/// # Errors
/// When a file can't be read or written, isn't a picture, or the name leads out of the folder.
pub fn compare_picture(folder: &Path, name: &str, picture: &Pixmap) -> Result<bool> {
    let encoded = png::encode(picture);
    let is_same = is_approved(folder, name, &encoded)?;
    match is_same {
        Some(true) => {}
        Some(false) => write(&folder.join(format!("{name}.new.png")), &encoded)?,
        None => write(&folder.join(format!("{name}.png")), &encoded)?,
    }
    Ok(is_same != Some(false))
}

/// The same for somebody who only wants to know, so nothing is written. True if there is no such file yet.
///
/// # Errors
/// As for [`compare_picture`].
pub fn has_same_picture(folder: &Path, name: &str, picture: &Pixmap) -> Result<bool> {
    let is_same = is_approved(folder, name, &png::encode(picture))?;
    Ok(is_same != Some(false))
}

/// Whether a picture has the pixels of `name.png` in a folder. Nothing if there is no such file.
fn is_approved(folder: &Path, name: &str, encoded: &[u8]) -> Result<Option<bool>> {
    let is_inside = Path::new(name)
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if name.is_empty() || !is_inside {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            format!("{name:?} can't be the name of a picture"),
        ));
    }
    match std::fs::read(folder.join(format!("{name}.png"))) {
        // Other programs write the same pixels in other ways.
        Ok(approved) => Ok(Some(
            approved == encoded || pixels(&approved)? == pixels(encoded)?,
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes a file so that nobody ever sees a part of it: tests run at the same time.
fn write(file: &Path, content: &[u8]) -> Result<()> {
    let id = std::thread::current().id();
    let part = file.with_extension(format!("{}.{id:?}.part", std::process::id()));
    std::fs::write(&part, content)?;
    std::fs::rename(&part, file)
}

/// The picture in a file, if it is one of a known kind.
pub fn decode_picture(file: &[u8]) -> Option<Picture> {
    if file.starts_with(b"glTF") {
        return Some(Picture::of_model(file.into()));
    }
    let mut picture = Picture::new(image(file, None)?);
    if Format::detect(file) == Some(Format::Svg) {
        picture.drawing = Some(file.into());
    }
    Some(picture)
}

/// The same drawing with so many pixels where it is shown larger than it is. Nothing if it isn't a drawing.
pub(crate) fn enlarged(picture: &Picture, size: (u32, u32)) -> Option<Picture> {
    let larger = image(picture.drawing.as_ref()?, Some(size))?;
    Some(Picture {
        larger: Some(Rc::new(larger)),
        ..picture.clone()
    })
}

fn image(file: &[u8], target: Option<(u32, u32)>) -> Option<Image> {
    let options = Options {
        target,
        ..Options::default()
    };
    let pixels = decode(file, options).ok()?;
    let packed = pixels
        .data
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| u32::from_le_bytes(*p));
    Pixmap::from_pixels(pixels.width, pixels.height, packed.collect()).map(Image::new)
}

/// The picture of `image.pixels`: rows of `width` pixels with four bytes each, not premultiplied. Nothing if these aren't whole rows.
pub fn picture_from(width: i32, colors: &[u8]) -> Option<Picture> {
    let width = u32::try_from(width).ok().filter(|width| *width > 0)?;
    let height = u32::try_from(colors.len() / 4 / width as usize).ok()?;
    let pixmap = Pixmap::from_straight(width, height, colors).filter(|_| height > 0)?;
    Some(Picture::new(Image::new(pixmap)))
}

/// The picture of `image.values`: rows of `width` numbers. Nothing if these aren't whole rows.
pub fn picture_of_values(width: i32, values: &List) -> Option<Picture> {
    let values = values.iter().map(|value| value.as_float() as f32);
    let numbers = Numbers::new(u32::try_from(width).ok()?, values.collect())?;
    Some(Picture::of_numbers(numbers))
}

fn pixels(file: &[u8]) -> Result<Pixels> {
    decode(file, Options::default())
        .map_err(|error| Error::new(ErrorKind::InvalidData, format!("{error:?}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn made_then_compared() {
        let folder = std::env::temp_dir().join(format!("mosaic-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut picture = Pixmap::new(3, 2);
        picture.pixels_mut().fill(0xff20_4060);
        assert!(compare_picture(&folder, "a", &picture).unwrap());
        assert!(compare_picture(&folder, "a", &picture).unwrap());
        assert!(!folder.join("a.new.png").exists());

        let before = std::fs::read(folder.join("a.png")).unwrap();
        picture.pixels_mut()[4] = 0xff20_4061;
        assert!(!compare_picture(&folder, "a", &picture).unwrap());
        assert_eq!(std::fs::read(folder.join("a.png")).unwrap(), before);
        // What was written is the new picture.
        std::fs::rename(folder.join("a.new.png"), folder.join("a.png")).unwrap();
        assert!(compare_picture(&folder, "a", &picture).unwrap());

        assert!(!compare_picture(&folder, "a", &Pixmap::new(2, 3)).unwrap());
        std::fs::write(folder.join("b.png"), "no picture").unwrap();
        assert_eq!(
            compare_picture(&folder, "b", &picture).unwrap_err().kind(),
            ErrorKind::InvalidData
        );
        for name in ["", "../a", "/a"] {
            assert_eq!(
                compare_picture(&folder, name, &picture).unwrap_err().kind(),
                ErrorKind::InvalidInput
            );
        }
        std::fs::remove_dir_all(folder).unwrap();
    }
}
