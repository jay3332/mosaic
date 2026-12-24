//! Reading the fonts of the system without copying them.
//!
//! A font with Chinese characters or emoji has 20 to 190 MB, and a text needs a few kB of it. A file that is mapped only takes memory for the parts that
//! are used, which the system shares between programs and can drop at any time.
//!
//! If somebody makes a mapped file shorter, the next look at what is missing ends the program. So only the folders are mapped that belong to the system,
//! which replaces files instead of changing them. All others are read.

use std::fs::File;
use std::path::Path;
use std::ptr::NonNull;
use std::sync::Arc;

use mosaic_text::FontData;

/// The folders with everything in them, without links.
#[cfg(target_os = "macos")]
const OF_THE_SYSTEM: &[&str] = &["/System/Library"];
#[cfg(target_os = "android")]
const OF_THE_SYSTEM: &[&str] = &["/system", "/product", "/vendor", "/apex"];
#[cfg(all(unix, not(any(target_vendor = "apple", target_os = "android"))))]
const OF_THE_SYSTEM: &[&str] = &["/usr/share", "/nix/store", "/gnu/store"];

/// Gives the bytes of a font, for `FontDb::set_loader`.
pub(crate) fn load(path: &Path) -> Option<FontData> {
    if is_of_the_system(path)
        && let Some(file) = File::open(path).ok().and_then(|file| Mapped::new(&file))
    {
        return Some(FontData::from_shared(Arc::new(file)));
    }
    std::fs::read(path).ok().map(FontData::from)
}

/// Whether nobody changes the file while a program runs. Links count as what they lead to.
fn is_of_the_system(path: &Path) -> bool {
    #[cfg(windows)]
    {
        // Windows doesn't let anybody shorten a mapped file. But one of the user couldn't be removed either.
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let real = |path: &Path| std::fs::canonicalize(path).ok();
        real(path)
            .zip(real(Path::new(&root)))
            .is_some_and(|(path, root)| path.starts_with(root))
    }
    // An app can't write anywhere else than into its own folder, and its fonts are part of it.
    #[cfg(target_os = "ios")]
    {
        let root = std::env::var_os("SIMULATOR_ROOT").unwrap_or_default();
        std::fs::canonicalize(path).is_ok_and(|path| {
            path.starts_with("/System/Library")
                || !root.is_empty()
                    && std::fs::canonicalize(root).is_ok_and(|root| path.starts_with(root))
        })
    }
    #[cfg(all(unix, not(target_os = "ios")))]
    std::fs::canonicalize(path)
        .is_ok_and(|path| OF_THE_SYSTEM.iter().any(|folder| path.starts_with(folder)))
}

/// A whole file.
struct Mapped {
    start: NonNull<u8>,
    bytes: usize,
}

// SAFETY: nobody writes to it.
unsafe impl Send for Mapped {}
// SAFETY: as above.
unsafe impl Sync for Mapped {}

impl AsRef<[u8]> for Mapped {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: that many bytes are there until this is dropped, and the file doesn't change.
        unsafe { std::slice::from_raw_parts(self.start.as_ptr(), self.bytes) }
    }
}

impl Mapped {
    fn new(file: &File) -> Option<Self> {
        let info = file.metadata().ok().filter(std::fs::Metadata::is_file)?;
        let bytes = usize::try_from(info.len())
            .ok()
            .filter(|n| (1..=isize::MAX as usize).contains(n))?;
        Some(Self {
            start: map(file, bytes)?,
            bytes,
        })
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        // SAFETY: it was mapped with this size, and nobody borrows it any more.
        #[cfg(unix)]
        unsafe {
            libc::munmap(self.start.as_ptr().cast(), self.bytes);
        }
        #[cfg(windows)]
        // SAFETY: as above.
        unsafe {
            use windows_sys::Win32::System::Memory::{MEMORY_MAPPED_VIEW_ADDRESS, UnmapViewOfFile};
            UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS {
                Value: self.start.as_ptr().cast(),
            });
        }
    }
}

#[cfg(unix)]
fn map(file: &File, bytes: usize) -> Option<NonNull<u8>> {
    use std::os::fd::AsRawFd as _;
    // SAFETY: a new place, and the file has that many bytes.
    let start = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            bytes,
            libc::PROT_READ,
            libc::MAP_PRIVATE,
            file.as_raw_fd(),
            0,
        )
    };
    (start != libc::MAP_FAILED)
        .then_some(start.cast())
        .and_then(NonNull::new)
}

#[cfg(windows)]
fn map(file: &File, _: usize) -> Option<NonNull<u8>> {
    use std::os::windows::io::AsRawHandle as _;
    use std::ptr::null;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READONLY,
    };
    // SAFETY: a valid file, all of it. What is mapped stays when the handle is closed.
    unsafe {
        let mapping = CreateFileMappingW(file.as_raw_handle(), null(), PAGE_READONLY, 0, 0, null());
        if mapping.is_null() {
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        CloseHandle(mapping);
        NonNull::new(view.Value.cast())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapped_files_have_the_same_bytes() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let mapped = Mapped::new(&File::open(&path).unwrap()).unwrap();
        assert_eq!(mapped.as_ref(), std::fs::read(&path).unwrap());
    }

    #[test]
    fn only_what_the_system_owns_is_mapped() {
        // An empty file can't be mapped, a folder isn't one.
        let folder = std::env::temp_dir().join(format!("mosaic-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let empty = folder.join("empty.ttf");
        std::fs::write(&empty, "").unwrap();
        assert!(Mapped::new(&File::open(&empty).unwrap()).is_none());
        assert!(!is_of_the_system(&empty));
        assert!(!is_of_the_system(&folder.join("missing")));
        #[cfg(target_os = "macos")]
        {
            assert!(is_of_the_system(Path::new(
                "/System/Library/Fonts/Apple Color Emoji.ttc"
            )));
            assert!(!is_of_the_system(Path::new("/Library/Fonts")));
            assert!(!is_of_the_system(Path::new(
                "/System/Volumes/Data/Library/Fonts"
            )));
            // Out of the folder again.
            let out = format!("/System/Library/../..{}", empty.display());
            assert!(!is_of_the_system(Path::new(&out)));
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
