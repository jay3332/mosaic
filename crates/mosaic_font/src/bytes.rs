//! Numbers in files, with the first byte as the largest.

/// Reads one after the other. Behind the end there is nothing.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (now, later) = self.0.split_at_checked(count)?;
        self.0 = later;
        Some(now)
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    pub fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }

    pub fn i16(&mut self) -> Option<i16> {
        self.u16().map(|n| n as i16)
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    /// A length or a place.
    pub fn size(&mut self) -> Option<usize> {
        self.u32()?.try_into().ok()
    }

    pub fn tag(&mut self) -> Option<Tag> {
        self.take(4).map(|b| [b[0], b[1], b[2], b[3]])
    }
}

/// The name of a table.
pub(crate) type Tag = [u8; 4];

pub(crate) fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Reader(data.get(at..)?).u16()
}

pub(crate) fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Reader(data.get(at..)?).u32()
}
