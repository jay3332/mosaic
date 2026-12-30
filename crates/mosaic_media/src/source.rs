//! What can be played, before anything of it is read.

use std::fs::File;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::{fmt, io};

use crate::decode::Input;

type Open = dyn Fn() -> io::Result<Box<dyn Input>> + Send + Sync;

/// A recording that can be opened, as often as it is needed: a file, bytes in memory, or something from the network.
#[derive(Clone)]
pub struct Source {
    name: Arc<str>,
    open: Arc<Open>,
    is_near: bool,
}

impl Source {
    /// A recording that may take a while to open. Two with the same name are the same recording.
    pub fn new(
        name: &str,
        open: impl Fn() -> io::Result<Box<dyn Input>> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            open: Arc::new(open),
            is_near: false,
        }
    }

    /// Something that comes as a whole, such as from the network. As long as somebody has it, it isn't loaded again: the sound and the pictures of a video are
    /// read by two.
    pub fn whole(
        name: &str,
        load: impl Fn() -> io::Result<Arc<[u8]>> + Send + Sync + 'static,
    ) -> Self {
        let known = Mutex::new(None::<Weak<[u8]>>);
        Self::new(name, move || {
            // The second one waits here until the first one has loaded it.
            let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(bytes) = known.as_ref().and_then(Weak::upgrade) {
                return Ok(Box::new(bytes));
            }
            let bytes = load()?;
            *known = Some(Arc::downgrade(&bytes));
            Ok(Box::new(bytes))
        })
    }

    /// A file.
    pub fn file(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let name = path.to_string_lossy().into_owned();
        let open = move || Ok(Box::new(File::open(&path)?) as Box<dyn Input>);
        Self {
            is_near: true,
            ..Self::new(&name, open)
        }
    }

    /// Bytes that are part of the program.
    pub fn bytes(name: &str, bytes: &'static [u8]) -> Self {
        let open = move || Ok(Box::new(bytes) as Box<dyn Input>);
        Self {
            is_near: true,
            ..Self::new(name, open)
        }
    }

    /// Bytes in memory.
    pub fn memory(name: &str, bytes: Arc<[u8]>) -> Self {
        let open = move || Ok(Box::new(Arc::clone(&bytes)) as Box<dyn Input>);
        Self {
            is_near: true,
            ..Self::new(name, open)
        }
    }

    /// What tells it from others: its address.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether opening and reading it takes no noticeable time.
    pub(crate) fn is_near(&self) -> bool {
        self.is_near
    }

    pub(crate) fn open(&self) -> io::Result<Box<dyn Input>> {
        (self.open)()
    }
}

impl PartialEq for Source {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl fmt::Debug for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Source").field(&self.name).finish()
    }
}
