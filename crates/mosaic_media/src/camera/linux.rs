//! Cameras of Linux: the kernel says which ones there are and who may use them, and GStreamer reads and decodes their pictures.

use std::ffi::{c_int, c_ulong};
use std::fs::File;
use std::io;
use std::os::fd::AsRawFd;
use std::path::PathBuf;

use super::{Blind, Eye, View};
use crate::decode::system::gstreamer::pictures;

/// `struct v4l2_capability`
#[repr(C)]
struct Capability {
    driver: [u8; 16],
    name: [u8; 32],
    bus: [u8; 32],
    version: u32,
    /// What all devices of this camera can do together.
    all: u32,
    /// What this one can do.
    own: u32,
    reserved: [u32; 3],
}

/// `struct v4l2_requestbuffers`
#[repr(C)]
struct Buffers {
    count: u32,
    kind: u32,
    memory: u32,
    capabilities: u32,
    flags: u32,
}

const VIDIOC_QUERYCAP: c_ulong = request(2, 0, size_of::<Capability>());
const VIDIOC_REQBUFS: c_ulong = request(3, 8, size_of::<Buffers>());
/// It gives pictures with one plane, and lets others read them from its memory.
const GIVES_PICTURES: u32 = 0x1;
const STREAMS: u32 = 0x0400_0000;
/// `own` counts.
const HAS_OWN: u32 = 0x8000_0000;

/// The number of a request to a camera, as most processors have it. `way` is 2 to read and 3 for both.
const fn request(way: u32, number: u32, size: usize) -> c_ulong {
    (way << 30 | (size as u32) << 16 | (b'V' as u32) << 8 | number) as c_ulong
}

/// A camera that can be opened.
struct Found {
    path: PathBuf,
    file: File,
    is_back: bool,
}

fn ask<T>(file: &File, request: c_ulong, with: &mut T) -> io::Result<()> {
    // SAFETY: the file is open, and each request below comes with the struct that it is for.
    let done: c_int = unsafe { libc::ioctl(file.as_raw_fd(), request as _, &raw mut *with) };
    if done < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The cameras of this computer, or why none can be used.
fn cameras() -> Result<Vec<Found>, Blind> {
    let (mut all, mut is_refused) = (Vec::new(), false);
    let mut paths: Vec<PathBuf> = std::fs::read_dir("/dev")
        .map_err(|_| Blind::NotFound)?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let number = name.strip_prefix("video");
            number.is_some_and(|number| number.parse::<u16>().is_ok())
        })
        .collect();
    paths.sort_by_key(|path| (path.as_os_str().len(), path.clone()));
    for path in paths {
        let file = match File::options().read(true).write(true).open(&path) {
            Ok(file) => file,
            Err(why) => {
                is_refused |= why.kind() == io::ErrorKind::PermissionDenied;
                continue;
            }
        };
        // SAFETY: these are numbers, for which zero is fine.
        let mut about: Capability = unsafe { std::mem::zeroed() };
        if ask(&file, VIDIOC_QUERYCAP, &mut about).is_err() {
            continue;
        }
        let can = if about.all & HAS_OWN != 0 {
            about.own
        } else {
            about.all
        };
        if can & GIVES_PICTURES == 0 || can & STREAMS == 0 {
            continue;
        }
        let name = String::from_utf8_lossy(&about.name).to_ascii_lowercase();
        let is_back = ["back", "rear"].iter().any(|way| name.contains(way));
        all.push(Found {
            path,
            file,
            is_back,
        });
    }
    match () {
        () if !all.is_empty() => Ok(all),
        () if is_refused => Err(Blind::Refused),
        () => Err(Blind::NotFound),
    }
}

/// Whether another program reads from it: only one can have its memory.
fn is_busy(file: &File) -> bool {
    let mut buffers = Buffers {
        count: 1,
        kind: 1,
        memory: 1,
        capabilities: 0,
        flags: 0,
    };
    let is_busy = ask(file, VIDIOC_REQBUFS, &mut buffers)
        .is_err_and(|why| why.raw_os_error() == Some(libc::EBUSY));
    buffers.count = 0;
    let _ = ask(file, VIDIOC_REQBUFS, &mut buffers);
    is_busy
}

/// See [`super::watch`].
pub(super) fn watch(eye: &mut Eye, is_front: bool) -> Blind {
    let all = match cameras() {
        Ok(all) => all,
        Err(why) => return why,
    };
    eye.begins(View {
        has_back: all.iter().any(|one| one.is_back),
        has_front: all.iter().any(|one| !one.is_back),
        ..View::default()
    });
    let wished = all.iter().position(|one| one.is_back != is_front);
    let Some(Found {
        path,
        file,
        is_back,
    }) = all.into_iter().nth(wished.unwrap_or(0))
    else {
        return Blind::NotFound;
    };
    if is_busy(&file) {
        return Blind::Busy;
    }
    drop(file);
    eye.view.is_front = !is_back;
    let source = format!("v4l2src device={}", path.display());
    // Most cameras are only fast in this size if they send JPEG files. What comes last is whatever they have.
    let forms = [
        "image/jpeg,width=1280,height=720,framerate=30/1 ! jpegdec",
        "video/x-raw,width=1280,height=720 ! identity",
        "decodebin",
    ];
    for form in forms {
        match see(eye, &format!("{source} ! {form}")) {
            Some(why) => return why,
            None if eye.is_over() => break,
            None => {}
        }
    }
    // Without a part of GStreamer, or because the camera has a form that nobody knows.
    Blind::Unsupported
}

/// Shows what these parts give. Nothing if they don't work.
fn see(eye: &mut Eye, parts: &str) -> Option<Blind> {
    let mut is_known = false;
    let _ = pictures::watch(parts, &mut |planes| {
        is_known = true;
        eye.look(planes, 0);
        !eye.is_over()
    });
    // Either it is gone, or nobody wants it any more.
    is_known.then_some(Blind::NotFound)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::super::{Camera, Seen, Sight};
    use super::*;

    #[test]
    fn numbers_of_the_kernel() {
        assert_eq!(VIDIOC_QUERYCAP, 0x8068_5600);
        assert_eq!(VIDIOC_REQBUFS, 0xc014_5608);
    }

    /// Without a camera: GStreamer paints something. It isn't on every computer.
    #[test]
    fn what_gstreamer_gives() {
        let (tell, told) = channel();
        let camera = Camera::new(move |_, seen| tell.send(seen).unwrap(), || {});
        let shared = Arc::new(super::super::Shared {
            state: std::sync::Mutex::new(super::super::State {
                is_seen: true,
                waits: Some(1),
                shots: vec![2],
                ..Default::default()
            }),
            tell: Arc::clone(&camera.tell),
        });
        let mut eye = Eye {
            shared: Arc::clone(&shared),
            see: Arc::clone(&camera.see),
            view: View::default(),
            pixels: Vec::new(),
            turned: Vec::new(),
        };
        // Red, as a camera with 720 rows would say it, and then it is gone.
        let source = "videotestsrc num-buffers=5 pattern=red ! video/x-raw,format=YUY2,width=1280,height=720";
        if see(&mut eye, source).is_none() {
            eprintln!("skipped: there is no GStreamer here");
            return;
        }
        let answers: Vec<Seen> = (0..2)
            .map(|_| told.recv_timeout(Duration::from_secs(5)).unwrap())
            .collect();
        assert!(
            matches!(&answers[0], Seen::Sight(Sight::Opened(view)) if view.size == (1280, 720))
        );
        assert!(matches!(&answers[1], Seen::Shot(Some(shot)) if shot.size == (1280, 720)));
        let picture = shared.lock().ready.take().expect("a picture");
        let [red, green, blue, _] = picture.pixels[1280 * 300 + 600].to_le_bytes();
        assert!(red > 250 && green < 5 && blue < 5, "{red} {green} {blue}");
    }
}
