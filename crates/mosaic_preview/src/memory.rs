//! Memory of this process.

/// Gives memory that is free back to the system. The allocator of glibc keeps it otherwise, for the next time that somebody needs some.
/// Others do this by themselves.
pub fn give_back() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: it can be called at any time, on any thread.
    unsafe {
        libc::malloc_trim(0);
    }
}
