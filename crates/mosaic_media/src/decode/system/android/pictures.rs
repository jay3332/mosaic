//! The pictures of videos. The decoder puts them where every phone can read them, whatever order it has them in itself.

use std::ptr::null_mut;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use super::{
    About, BEFORE, Bytes, ENDED, Error, Facts, File, Input, LATER, Media, OTHER_BUFFERS,
    OTHER_FORMAT, Object, close, read, size,
};
use crate::picture::Frames;
use crate::picture::android::Reader;
use crate::picture::convert::{Colors, Matrix, Planes};

struct Film {
    media: &'static Media,
    bytes: *mut Bytes,
    source: Object,
    extractor: Object,
    codec: Object,
    /// It lives longer than the decoder, which paints into it.
    reader: Option<Reader>,
    length: Option<Duration>,
    quarters: u8,
    colors: Colors,
    is_fed: bool,
    is_over: bool,
    is_known: bool,
}

// SAFETY: the objects may be used from any thread, and only one has them.
unsafe impl Send for Film {}

/// Decodes the pictures of a file.
pub(crate) fn open(input: Box<dyn Input>) -> Result<Box<dyn Frames>, Error> {
    let media = Media::get().ok_or(Error::Unsupported)?;
    let file = File {
        input,
        problem: None,
    };
    // SAFETY: the functions exist, and what they give is taken back in `drop`.
    let mut this = unsafe {
        Film {
            media,
            bytes: Box::into_raw(Box::new(Bytes(Mutex::new(file)))),
            source: (media.AMediaDataSource_new)(),
            extractor: (media.AMediaExtractor_new)(),
            codec: null_mut(),
            reader: None,
            length: None,
            quarters: 0,
            colors: Colors::default(),
            is_fed: false,
            is_over: false,
            is_known: false,
        }
    };
    if this.source.is_null() || this.extractor.is_null() {
        return Err(Error::Unsupported);
    }
    // SAFETY: the objects live, and what the functions get lives longer than the extractor.
    let count = unsafe {
        (media.AMediaDataSource_setUserdata)(this.source, this.bytes.cast());
        (media.AMediaDataSource_setReadAt)(this.source, read);
        (media.AMediaDataSource_setGetSize)(this.source, size);
        (media.AMediaDataSource_setClose)(this.source, close);
        if (media.AMediaExtractor_setDataSourceCustom)(this.extractor, this.source) != 0 {
            return Err(this.problem().unwrap_or(Error::Unsupported));
        }
        (media.AMediaExtractor_getTrackCount)(this.extractor)
    };
    for track in 0..count {
        // SAFETY: the extractor lives and has this track.
        let format = unsafe { (media.AMediaExtractor_getTrackFormat)(this.extractor, track) };
        if format.is_null() {
            continue;
        }
        let format = Facts { media, format };
        // Sound in the file isn't decoded.
        let is_film = format
            .text(c"mime")
            .is_some_and(|kind| kind.to_bytes().starts_with(b"video/"));
        if is_film {
            // SAFETY: as above.
            unsafe { (media.AMediaExtractor_selectTrack)(this.extractor, track) };
            this.begin(&format)?;
            return Ok(Box::new(this));
        }
    }
    Err(this.problem().unwrap_or(Error::Unsupported))
}

impl Film {
    /// Starts a decoder for a track.
    fn begin(&mut self, format: &Facts) -> Result<(), Error> {
        let media = self.media;
        let number = |name| format.number(name).filter(|number| *number > 0);
        let (Some(width), Some(height)) = (number(c"width"), number(c"height")) else {
            return Err(Error::Unsupported);
        };
        self.quarters = (number(c"rotation-degrees").unwrap_or(0) / 90 % 4) as u8;
        self.length = (format.long(c"durationUs"))
            .and_then(|length| u64::try_from(length).ok())
            .filter(|length| *length > 0)
            .map(Duration::from_micros);
        self.look(format, height);
        let reader = Reader::new(width, height).ok_or(Error::Unsupported)?;
        let window = reader.window().ok_or(Error::Unsupported)?;
        self.reader = Some(reader);
        let kind = format.text(c"mime").ok_or(Error::Unsupported)?;
        // SAFETY: the format and the window live, and nothing is allowed for the key.
        unsafe {
            self.codec = (media.AMediaCodec_createDecoderByType)(kind.as_ptr());
            if self.codec.is_null() {
                return Err(Error::Unsupported);
            }
            let configure = media.AMediaCodec_configure;
            if configure(self.codec, format.format, window, null_mut(), 0) != 0
                || (media.AMediaCodec_start)(self.codec) != 0
            {
                return Err(Error::Unsupported);
            }
        }
        Ok(())
    }

    /// Reads how colors are meant.
    fn look(&mut self, format: &Facts, height: i32) {
        let usual = Colors::usual(height.unsigned_abs() as usize);
        self.colors = Colors {
            matrix: match format.number(c"color-standard") {
                Some(1) => Matrix::Bt709,
                Some(2 | 4) => Matrix::Bt601,
                Some(6) => Matrix::Bt2020,
                _ => usual.matrix,
            },
            is_full: format.number(c"color-range") == Some(1),
        };
    }

    /// Gives the decoder more of the file, if it takes some.
    fn feed(&mut self) -> bool {
        let media = self.media;
        if self.is_fed {
            return false;
        }
        // SAFETY: the codec and the extractor live. A buffer that was given may be written until it is given back.
        unsafe {
            let at = (media.AMediaCodec_dequeueInputBuffer)(self.codec, 0);
            let Ok(at) = usize::try_from(at) else {
                return false;
            };
            let mut size = 0;
            let buffer = (media.AMediaCodec_getInputBuffer)(self.codec, at, &mut size);
            let count = if buffer.is_null() {
                -1
            } else {
                (media.AMediaExtractor_readSampleData)(self.extractor, buffer, size)
            };
            let queue = media.AMediaCodec_queueInputBuffer;
            if let Ok(count) = usize::try_from(count) {
                let time = (media.AMediaExtractor_getSampleTime)(self.extractor);
                queue(self.codec, at, 0, count, time.cast_unsigned(), 0);
                (media.AMediaExtractor_advance)(self.extractor);
            } else {
                queue(self.codec, at, 0, 0, 0, ENDED);
                self.is_fed = true;
            }
        }
        true
    }

    /// The picture that the decoder has just painted. It comes a moment later.
    fn wait(&self, see: &mut dyn FnMut(&Planes<'_>)) -> bool {
        const PATIENCE: Duration = Duration::from_millis(2);
        const TIMES: u32 = 250;
        let Some(reader) = &self.reader else {
            return false;
        };
        (0..TIMES).any(|_| {
            let is_there = reader.take(false, self.colors, see);
            if !is_there {
                std::thread::sleep(PATIENCE);
            }
            is_there
        })
    }

    /// What the disk or the network said.
    fn problem(&self) -> Option<Error> {
        // SAFETY: it lives as long as this.
        let bytes = unsafe { &*self.bytes };
        let mut file = bytes.0.lock().unwrap_or_else(PoisonError::into_inner);
        file.problem.take().map(Error::Input)
    }
}

impl Frames for Film {
    fn length(&self) -> Option<Duration> {
        self.length
    }

    fn quarters(&self) -> u8 {
        self.quarters
    }

    fn next(&mut self, see: &mut dyn FnMut(Duration, &Planes<'_>)) -> Result<bool, Error> {
        /// In millionths of a second, and how often.
        const PATIENCE: i64 = 10_000;
        const TIMES: u32 = 500;
        let media = self.media;
        let mut idle = 0;
        while !self.is_over {
            let is_fed = self.feed();
            let mut about = About::default();
            // SAFETY: the codec lives, and the pointer is valid.
            let at = unsafe {
                (media.AMediaCodec_dequeueOutputBuffer)(self.codec, &mut about, PATIENCE)
            };
            match at {
                0.. => {
                    self.is_over = about.flags & ENDED != 0;
                    let has_picture = about.size > 0;
                    // SAFETY: the buffer was given, and isn't used any more.
                    unsafe {
                        let give_back = media.AMediaCodec_releaseOutputBuffer;
                        give_back(self.codec, at.unsigned_abs(), has_picture);
                    }
                    let time = Duration::from_micros(about.time.max(0).unsigned_abs());
                    if has_picture {
                        if !self.wait(&mut |planes| see(time, planes)) {
                            return Err(Error::Unsupported);
                        }
                        self.is_known = true;
                        return Ok(true);
                    }
                    idle = 0;
                }
                OTHER_FORMAT => {
                    // SAFETY: the codec lives.
                    let format = unsafe { (media.AMediaCodec_getOutputFormat)(self.codec) };
                    if !format.is_null() {
                        let format = Facts { media, format };
                        let height = format.number(c"height").unwrap_or(0);
                        self.look(&format, height);
                    }
                    idle = 0;
                }
                OTHER_BUFFERS => {}
                LATER => {
                    idle = if is_fed { 0 } else { idle + 1 };
                    if idle == TIMES {
                        return Err(Error::Unsupported);
                    }
                }
                // A damaged end is an end.
                _ => self.is_over = true,
            }
        }
        match self.problem() {
            Some(problem) => Err(problem),
            None if !self.is_known => Err(Error::Unsupported),
            None => Ok(false),
        }
    }

    fn seek(&mut self, to: Duration) -> Result<(), Error> {
        let to = i64::try_from(to.as_micros()).unwrap_or(i64::MAX);
        // SAFETY: the extractor and the codec live.
        let is_there = unsafe {
            (self.media.AMediaExtractor_seekTo)(self.extractor, to, BEFORE) == 0
                && (self.media.AMediaCodec_flush)(self.codec) == 0
        };
        if !is_there {
            return Err(self.problem().unwrap_or(Error::Unsupported));
        }
        self.is_fed = false;
        self.is_over = false;
        Ok(())
    }
}

impl Drop for Film {
    fn drop(&mut self) {
        let media = self.media;
        // SAFETY: once the extractor is gone, nobody uses the source, and then nobody uses the bytes. The reader goes last.
        unsafe {
            if !self.codec.is_null() {
                (media.AMediaCodec_stop)(self.codec);
                (media.AMediaCodec_delete)(self.codec);
            }
            if !self.extractor.is_null() {
                (media.AMediaExtractor_delete)(self.extractor);
            }
            if !self.source.is_null() {
                (media.AMediaDataSource_delete)(self.source);
            }
            drop(Box::from_raw(self.bytes));
        }
    }
}
