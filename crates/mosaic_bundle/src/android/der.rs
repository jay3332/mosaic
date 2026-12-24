//! The encoding of keys and certificates (DER of ASN.1).

pub(crate) const NULL: &[u8] = &[5, 0];
/// The kinds that appear here, encoded.
pub(crate) const RSA: &[u8] = &[6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 1];
pub(crate) const RSA_SHA256: &[u8] = &[6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 11];
pub(crate) const SHA256: &[u8] = &[6, 9, 0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 1];
pub(crate) const DATA: &[u8] = &[6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, 1];
pub(crate) const SIGNED_DATA: &[u8] = &[6, 9, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 7, 2];
pub(crate) const COMMON_NAME: &[u8] = &[6, 3, 0x55, 4, 3];
pub(crate) const COUNTRY: &[u8] = &[6, 3, 0x55, 4, 6];
pub(crate) const ORGANIZATION: &[u8] = &[6, 3, 0x55, 4, 10];

pub(crate) fn tagged(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let size = content.len();
    if size < 128 {
        out.push(size as u8);
    } else {
        let bytes = (size as u32).to_be_bytes();
        let zeros = bytes.iter().take_while(|b| **b == 0).count();
        out.push(0x80 | (4 - zeros) as u8);
        out.extend(&bytes[zeros..]);
    }
    out.extend(content);
    out
}

pub(crate) fn sequence(parts: &[Vec<u8>]) -> Vec<u8> {
    tagged(0x30, &parts.concat())
}

/// From bytes that have a zero in front where that is needed.
pub(crate) fn integer(bytes: &[u8]) -> Vec<u8> {
    tagged(2, bytes)
}

/// Reads one value after the other.
#[derive(Clone)]
pub(crate) struct Reader<'a>(pub &'a [u8]);

impl<'a> Reader<'a> {
    /// The next value with everything that belongs to it, and its content.
    fn next(&mut self) -> Option<(&'a [u8], &'a [u8])> {
        let (mut size, mut start) = (usize::from(*self.0.get(1)?), 2);
        if size >= 128 {
            let count = size - 128;
            start += count;
            let bytes = self.0.get(2..start).filter(|_| (1..=4).contains(&count))?;
            size = bytes.iter().fold(0, |v, b| v << 8 | usize::from(*b));
        }
        let end = start.checked_add(size)?;
        let whole = self.0.get(..end)?;
        self.0 = &self.0[end..];
        Some((whole, &whole[start..]))
    }

    /// The content of the next value, which has to be of this kind.
    pub fn take(&mut self, tag: u8) -> Option<&'a [u8]> {
        (*self.0.first()? == tag)
            .then(|| self.next())
            .flatten()
            .map(|v| v.1)
    }

    pub fn inside(&mut self, tag: u8) -> Option<Reader<'a>> {
        self.take(tag).map(Reader)
    }

    /// The next value as it is.
    pub fn whole(&mut self) -> Option<&'a [u8]> {
        self.next().map(|v| v.0)
    }
}
