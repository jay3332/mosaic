//! For systems on which a program can't reach another one, such as WebAssembly in a browser.

use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::Nobody;
use crate::wire::Timed;

pub(crate) fn folders() -> Vec<PathBuf> {
    Vec::new()
}

pub(crate) fn waiting(_: &Path) -> io::Result<Vec<u32>> {
    Ok(Vec::new())
}

pub(crate) fn prepare(_: &Path) -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

pub(crate) fn listen(_: &Path, _: u32) -> io::Result<Listener> {
    Err(ErrorKind::Unsupported.into())
}

pub(crate) fn connect(_: &Path, _: u32) -> Result<Stream, Nobody> {
    Err(Nobody::Gone)
}

/// There is none.
#[derive(Debug)]
pub(crate) enum Listener {}

impl Listener {
    pub fn accept(&self) -> io::Result<Option<Stream>> {
        match *self {}
    }

    pub fn end(&self) {
        match *self {}
    }
}

/// There is none.
#[derive(Debug)]
pub(crate) enum Stream {}

impl Stream {
    pub fn another(&self) -> io::Result<Self> {
        match *self {}
    }

    pub fn end(&self) {
        match *self {}
    }
}

impl Read for Stream {
    fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
        match *self {}
    }
}

impl Write for Stream {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        match *self {}
    }

    fn flush(&mut self) -> io::Result<()> {
        match *self {}
    }
}

impl Timed for Stream {
    fn wait_at_most(&mut self, _: Option<Duration>) -> io::Result<()> {
        match *self {}
    }
}
