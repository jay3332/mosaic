//! Pixels shared with the display server.

use std::ptr::NonNull;

/// Memory that is given back when it is dropped.
pub(super) struct Memory {
    start: NonNull<u8>,
    len: usize,
    kind: Kind,
}

enum Kind {
    /// A file in memory.
    #[cfg(feature = "wayland")]
    File(i32),
    /// A System V segment, which is what X11 shares.
    #[cfg(feature = "x11")]
    Segment(i32),
    /// Not shared at all.
    #[cfg(feature = "x11")]
    Private,
}

impl Memory {
    /// A file in memory of this many bytes, all zero.
    #[cfg(feature = "wayland")]
    pub(super) fn file(len: usize) -> Option<Self> {
        // SAFETY: plain system calls with valid arguments; the results are checked.
        unsafe {
            let fd = libc::memfd_create(
                c"mosaic".as_ptr(),
                libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
            );
            if fd < 0 {
                return None;
            }
            let start = if libc::ftruncate(fd, len as libc::off_t) == 0 {
                // A server that maps the file can rely on it not shrinking.
                libc::fcntl(fd, libc::F_ADD_SEALS, libc::F_SEAL_SHRINK);
                map(
                    fd,
                    len,
                    libc::PROT_READ | libc::PROT_WRITE,
                    libc::MAP_SHARED,
                )
            } else {
                None
            };
            let Some(start) = start else {
                libc::close(fd);
                return None;
            };
            Some(Self {
                start,
                len,
                kind: Kind::File(fd),
            })
        }
    }

    /// A System V segment of this many bytes, all zero.
    #[cfg(feature = "x11")]
    pub(super) fn segment(len: usize) -> Option<Self> {
        // SAFETY: plain system calls with valid arguments; the results are checked.
        unsafe {
            let id = libc::shmget(libc::IPC_PRIVATE, len, libc::IPC_CREAT | 0o600);
            if id < 0 {
                return None;
            }
            let start = libc::shmat(id, std::ptr::null(), 0);
            if start as isize == -1 {
                libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
                return None;
            }
            Some(Self {
                start: NonNull::new(start.cast())?,
                len,
                kind: Kind::Segment(id),
            })
        }
    }

    /// Memory for a server that can't share any.
    #[cfg(feature = "x11")]
    pub(super) fn private(len: usize) -> Option<Self> {
        let flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS;
        // SAFETY: a new mapping at an address the system chooses.
        let start = unsafe { map(-1, len, libc::PROT_READ | libc::PROT_WRITE, flags)? };
        Some(Self {
            start,
            len,
            kind: Kind::Private,
        })
    }

    /// The file, for sending it to a server.
    #[cfg(feature = "wayland")]
    pub(super) fn descriptor(&self) -> i32 {
        match self.kind {
            Kind::File(fd) => fd,
            #[cfg(feature = "x11")]
            _ => -1,
        }
    }

    /// The segment, if it is one.
    #[cfg(feature = "x11")]
    pub(super) fn segment_id(&self) -> Option<i32> {
        match self.kind {
            Kind::Segment(id) => Some(id),
            _ => None,
        }
    }

    /// Frees a segment as soon as nobody uses it, even when the program crashes. To be called when the server is attached.
    #[cfg(feature = "x11")]
    pub(super) fn forget_segment(&self) {
        if let Kind::Segment(id) = self.kind {
            // SAFETY: the segment stays usable for those who are attached.
            unsafe { libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut()) };
        }
    }

    pub(super) fn len(&self) -> usize {
        self.len
    }

    /// The first of `count` pixels.
    pub(super) fn pixels(&self, count: usize) -> *mut u32 {
        assert!(count * 4 <= self.len);
        self.start.as_ptr().cast()
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: the memory was mapped by the matching call and nobody has a reference to it any more.
        unsafe {
            match self.kind {
                #[cfg(feature = "wayland")]
                Kind::File(fd) => {
                    libc::munmap(self.start.as_ptr().cast(), self.len);
                    libc::close(fd);
                }
                #[cfg(feature = "x11")]
                Kind::Segment(id) => {
                    libc::shmdt(self.start.as_ptr().cast());
                    libc::shmctl(id, libc::IPC_RMID, std::ptr::null_mut());
                }
                #[cfg(feature = "x11")]
                Kind::Private => {
                    libc::munmap(self.start.as_ptr().cast(), self.len);
                }
            }
        }
    }
}

/// # Safety
/// As for `mmap` without an address: `fd` must be valid for `flags`.
unsafe fn map(fd: i32, len: usize, protection: i32, flags: i32) -> Option<NonNull<u8>> {
    // SAFETY: the system chooses a free address.
    let start = unsafe { libc::mmap(std::ptr::null_mut(), len, protection, flags, fd, 0) };
    if start == libc::MAP_FAILED {
        return None;
    }
    NonNull::new(start.cast())
}

/// A file received from a server, mapped for reading: keyboard layouts.
#[cfg(feature = "wayland")]
pub(super) fn read_file(fd: i32, len: usize) -> Option<Vec<u8>> {
    // SAFETY: a private mapping of a file that others may still write to: the bytes are copied before anything looks at them.
    unsafe {
        let start = map(fd, len, libc::PROT_READ, libc::MAP_PRIVATE)?;
        let mut bytes = Vec::with_capacity(len);
        std::ptr::copy_nonoverlapping(start.as_ptr(), bytes.as_mut_ptr(), len);
        bytes.set_len(len);
        libc::munmap(start.as_ptr().cast(), len);
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_starts_empty_and_can_be_written() {
        let kinds = [
            #[cfg(feature = "wayland")]
            Memory::file(8192),
            #[cfg(feature = "x11")]
            Memory::segment(8192),
            #[cfg(feature = "x11")]
            Memory::private(8192),
        ];
        for memory in kinds {
            let memory = memory.expect("memory");
            assert_eq!(memory.len(), 8192);
            // SAFETY: the memory has that many pixels and nothing else uses it.
            let pixels = unsafe { std::slice::from_raw_parts_mut(memory.pixels(2048), 2048) };
            assert!(pixels.iter().all(|&p| p == 0));
            pixels.fill(0x0102_0304);
            #[cfg(feature = "wayland")]
            if memory.descriptor() >= 0 {
                assert_eq!(read_file(memory.descriptor(), 4).unwrap(), [4, 3, 2, 1]);
            }
        }
    }
}
