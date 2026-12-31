//! New secrets: what `random.secret` gives.

/// This many random bytes in the signs of an address, from the system. Nothing if the system has none, and then nobody makes up others.
#[cfg(not(target_family = "wasm"))]
pub fn fresh(bytes: usize) -> Option<String> {
    let mut data = vec![0; bytes];
    getrandom::fill(&mut data).ok()?;
    Some(in_address(&data))
}

/// Base64 without the signs that mean something in an address: `-` and `_` for `+` and `/`, and no `=`.
pub fn in_address(data: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut text = String::with_capacity(data.len().div_ceil(3) * 4);
    for part in data.chunks(3) {
        let byte = |at: usize| u32::from(part.get(at).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for at in 0..=part.len() {
            text.push(char::from(SIGNS[(bits >> (18 - 6 * at) & 63) as usize]));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_of_an_address() {
        // RFC 7636, appendix A, and RFC 4648, section 10.
        assert_eq!(in_address(&[3, 236, 255, 224, 193]), "A-z_4ME");
        for (data, text) in [("", ""), ("f", "Zg"), ("fo", "Zm8"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(in_address(data.as_bytes()), text);
        }
    }

    #[test]
    fn each_is_another_one() {
        let (a, b) = (fresh(32).unwrap(), fresh(32).unwrap());
        assert_eq!((a.len(), b.len()), (43, 43));
        assert_ne!(a, b);
    }
}
