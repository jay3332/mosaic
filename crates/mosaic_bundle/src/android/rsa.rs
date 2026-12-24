//! Just enough of RSA to sign packages: numbers, keys and signatures of PKCS #1 with SHA-256.
//!
//! It runs on the computer of the person who has the key, on files of their own. It isn't written against somebody who measures how long it
//! takes, so don't use it in a server.

use super::der::{self, Reader};
use crate::Error;
use crate::hash::{base64, sha256};

/// The lowest part first, without zeros at the top.
type Number = Vec<u64>;

fn from_bytes(bytes: &[u8]) -> Number {
    let part = |c: &[u8]| c.iter().fold(0, |v, b| v << 8 | u64::from(*b));
    trim(bytes.rchunks(8).map(part).collect())
}

fn to_bytes(n: &[u64], size: usize) -> Vec<u8> {
    let mut bytes: Vec<u8> = n.iter().flat_map(|v| v.to_le_bytes()).collect();
    bytes.resize(size, 0);
    bytes.reverse();
    bytes
}

/// For DER: as short as it can be, with a zero in front if the number would look negative.
fn signed_bytes(n: &[u64]) -> Vec<u8> {
    let bytes = to_bytes(n, n.len() * 8);
    let zeros = bytes.iter().take_while(|b| **b == 0).count();
    let bytes = &bytes[zeros..];
    let mut out = Vec::new();
    if bytes.first().is_none_or(|b| b >> 7 == 1) {
        out.push(0);
    }
    out.extend(bytes);
    out
}

fn trim(mut n: Number) -> Number {
    while n.last() == Some(&0) {
        n.pop();
    }
    n
}

fn is_less(a: &[u64], b: &[u64]) -> bool {
    let at = |n: &[u64], i: usize| n.get(i).copied().unwrap_or(0);
    let top = (0..a.len().max(b.len()))
        .rev()
        .find(|i| at(a, *i) != at(b, *i));
    top.is_some_and(|i| at(a, i) < at(b, i))
}

/// Takes `b` away, and says whether it was larger.
fn subtract(a: &mut [u64], b: &[u64]) -> bool {
    let mut borrow = false;
    for (i, a) in a.iter_mut().enumerate() {
        let (v, one) = a.overflowing_sub(b.get(i).copied().unwrap_or(0));
        let (v, two) = v.overflowing_sub(borrow.into());
        *a = v;
        borrow = one || two;
    }
    borrow
}

fn multiply(a: &[u64], b: &[u64]) -> Number {
    let mut out = vec![0; a.len() + b.len()];
    for (i, x) in a.iter().enumerate() {
        let mut carry = 0;
        for (j, y) in b.iter().enumerate() {
            let v = u128::from(*x) * u128::from(*y) + u128::from(out[i + j]) + carry;
            out[i + j] = v as u64;
            carry = v >> 64;
        }
        out[i + b.len()] = carry as u64;
    }
    trim(out)
}

/// What is left after dividing by a small number.
fn small_rest(n: &[u64], by: u64) -> u64 {
    let step = |rest: u128, v: &u64| (rest << 64 | u128::from(*v)) % u128::from(by);
    n.iter().rev().fold(0, step) as u64
}

/// What is left after dividing, a bit at a time.
fn rest(n: &[u64], by: &[u64]) -> Number {
    let mut out = vec![0; by.len() + 1];
    for v in n.iter().rev() {
        for bit in (0..64).rev() {
            let mut carry = v >> bit & 1;
            for o in &mut out {
                (*o, carry) = (*o << 1 | carry, *o >> 63);
            }
            if !is_less(&out, by) {
                subtract(&mut out, by);
            }
        }
    }
    trim(out)
}

/// Multiplies with Montgomery's method, which needs no division. The modulus has to be odd.
struct Modulus {
    n: Number,
    /// `-1 / n` in the last 64 bits.
    inverse: u64,
    /// The number that brings others into the form for multiplying.
    square: Number,
}

impl Modulus {
    fn new(n: &[u64]) -> Modulus {
        // Each step doubles the number of bits that are right.
        let mut inverse = 1u64;
        for _ in 0..6 {
            inverse = inverse.wrapping_mul(2u64.wrapping_sub(n[0].wrapping_mul(inverse)));
        }
        let mut power = vec![0; 2 * n.len() + 1];
        power[2 * n.len()] = 1;
        let mut square = rest(&power, n);
        square.resize(n.len(), 0);
        Modulus {
            n: n.to_vec(),
            inverse: inverse.wrapping_neg(),
            square,
        }
    }

    fn multiply(&self, a: &[u64], b: &[u64]) -> Number {
        let size = self.n.len();
        let mut t = vec![0u64; size + 2];
        for x in &a[..size] {
            let mut carry = 0;
            for (t, y) in t.iter_mut().zip(&b[..size]) {
                let v = u128::from(*x) * u128::from(*y) + u128::from(*t) + carry;
                *t = v as u64;
                carry = v >> 64;
            }
            let v = u128::from(t[size]) + carry;
            t[size] = v as u64;
            t[size + 1] = (v >> 64) as u64;
            let m = t[0].wrapping_mul(self.inverse);
            let mut carry = 0;
            for (t, y) in t.iter_mut().zip(&self.n) {
                let v = u128::from(m) * u128::from(*y) + u128::from(*t) + carry;
                *t = v as u64;
                carry = v >> 64;
            }
            let v = u128::from(t[size]) + carry;
            t[size] = v as u64;
            t[size + 1] += (v >> 64) as u64;
            // The lowest part is zero now.
            t.copy_within(1.., 0);
            t[size + 1] = 0;
        }
        if !is_less(&t, &self.n) {
            subtract(&mut t, &self.n);
        }
        t.truncate(size);
        t
    }

    /// `base` to the power of `exponent`. The base has to be smaller than the modulus.
    fn power(&self, base: &[u64], exponent: &[u64]) -> Number {
        let mut base = base.to_vec();
        base.resize(self.n.len(), 0);
        let mut one = vec![0; self.n.len()];
        one[0] = 1;
        let base = self.multiply(&base, &self.square);
        let mut out = self.multiply(&one, &self.square);
        for v in exponent.iter().rev() {
            for bit in (0..64).rev() {
                out = self.multiply(&out, &out);
                if v >> bit & 1 == 1 {
                    out = self.multiply(&out, &base);
                }
            }
        }
        trim(self.multiply(&out, &one))
    }
}

const EXPONENT: u64 = 65537;

fn random(bits: usize) -> Result<Number, Error> {
    let mut bytes = vec![0; bits / 8];
    getrandom::fill(&mut bytes).map_err(|_| {
        Error::Key("can't be made, because the system gives no random numbers".into())
    })?;
    let mut n = from_bytes(&bytes);
    n.resize(bits / 64, 0);
    Ok(n)
}

fn is_prime(n: &[u64]) -> Result<bool, Error> {
    let small = (3..2000)
        .step_by(2)
        .filter(|i| (3..*i).step_by(2).all(|j| i % j != 0));
    if small.into_iter().any(|p| small_rest(n, p) == 0) {
        return Ok(false);
    }
    // Miller and Rabin: a number that isn't prime passes each round with a chance of less than a quarter, and with this many bits far less.
    let mut less = n.to_vec();
    less[0] -= 1;
    let twos = less
        .iter()
        .position(|v| *v != 0)
        .map_or(0, |i| i * 64 + less[i].trailing_zeros() as usize);
    let odd: Number = trim(
        (twos / 64..less.len())
            .map(|i| {
                let high = less.get(i + 1).copied().unwrap_or(0);
                (u128::from(high) << 64 | u128::from(less[i])).wrapping_shr(twos as u32 % 64) as u64
            })
            .collect(),
    );
    let modulus = Modulus::new(n);
    'rounds: for _ in 0..16 {
        // Below the number, because its two highest bits are set and these aren't.
        let mut base = random(n.len() * 64)?;
        base[n.len() - 1] >>= 2;
        base[0] |= 2;
        let mut x = modulus.power(&base, &odd);
        if x == [1] || x == less {
            continue;
        }
        for _ in 1..twos {
            x = modulus.power(&x, &[2]);
            if x == less {
                continue 'rounds;
            }
        }
        return Ok(false);
    }
    Ok(true)
}

fn prime(bits: usize) -> Result<Number, Error> {
    loop {
        let mut n = random(bits)?;
        n[0] |= 1;
        // So that the product of two has all of its bits.
        n[bits / 64 - 1] |= 3 << 62;
        if small_rest(&n, EXPONENT) != 1 && is_prime(&n)? {
            return Ok(n);
        }
    }
}

/// A private key. It has no `Debug`, so that it can't get into a message.
pub(crate) struct Key {
    n: Number,
    e: Number,
    d: Number,
}

impl Key {
    /// A new key with 2048 bits, and the same in the form of PKCS #8.
    pub fn generate() -> Result<(Key, Vec<u8>), Error> {
        Key::with_bits(2048)
    }

    fn with_bits(bits: usize) -> Result<(Key, Vec<u8>), Error> {
        let p = prime(bits / 2)?;
        let mut q = prime(bits / 2)?;
        while q == p {
            q = prime(bits / 2)?;
        }
        let (p, q) = if is_less(&p, &q) { (q, p) } else { (p, q) };
        let minus_one = |n: &Number| {
            let mut n = n.clone();
            n[0] -= 1;
            n
        };
        let (p1, q1) = (minus_one(&p), minus_one(&q));
        let phi = multiply(&p1, &q1);
        // d = (1 + k * phi) / e for the k with which that has no rest. e is a prime, so its inverses are powers.
        let small = small_rest(&phi, EXPONENT);
        let inverse = (0..EXPONENT - 2).fold(1, |v, _| v * small % EXPONENT);
        let mut d = multiply(&phi, &[EXPONENT - inverse]);
        let mut carry = true;
        for v in &mut d {
            (*v, carry) = v.overflowing_add(carry.into());
        }
        let mut left = 0u128;
        for v in d.iter_mut().rev() {
            let all = left << 64 | u128::from(*v);
            *v = (all / u128::from(EXPONENT)) as u64;
            left = all % u128::from(EXPONENT);
        }
        debug_assert_eq!(left, 0);
        let d = trim(d);
        let mut exponent = p.clone();
        exponent[0] -= 2;
        let coefficient = Modulus::new(&p).power(&rest(&q, &p), &exponent);
        let key = Key {
            n: multiply(&p, &q),
            e: vec![EXPONENT],
            d,
        };
        let (dp, dq) = (rest(&key.d, &p1), rest(&key.d, &q1));
        let numbers = [
            &vec![],
            &key.n,
            &key.e,
            &key.d,
            &p,
            &q,
            &dp,
            &dq,
            &coefficient,
        ];
        let numbers: Vec<Vec<u8>> = numbers
            .iter()
            .map(|n| der::integer(&signed_bytes(n)))
            .collect();
        let inner = der::sequence(&numbers);
        let outer = der::sequence(&[
            der::integer(&[0]),
            der::sequence(&[der::RSA.to_vec(), der::NULL.to_vec()]),
            der::tagged(4, &inner),
        ]);
        Ok((key, outer))
    }

    /// Reads the form of PKCS #8, or the older one of PKCS #1. `None` for keys of other kinds.
    pub fn read(data: &[u8]) -> Option<Key> {
        let mut all = Reader(data).inside(0x30)?;
        all.take(2)?;
        // A list with the kind of key in front of the key, or the key itself.
        if let Some(mut kind) = all.clone().inside(0x30) {
            if der::tagged(6, kind.take(6)?) != der::RSA {
                return None;
            }
            all.take(0x30)?;
            all = Reader(all.take(4)?).inside(0x30)?;
            all.take(2)?;
        }
        let mut number = || Some(from_bytes(all.take(2)?));
        let key = Key {
            n: number()?,
            e: number()?,
            d: number()?,
        };
        let is_good = key.n.first()? & 1 == 1 && key.n.len() >= 16 && !key.e.is_empty();
        (is_good && is_less(&key.d, &key.n)).then_some(key)
    }

    /// `SubjectPublicKeyInfo`, as certificates have it.
    pub fn public(&self) -> Vec<u8> {
        let numbers = [&self.n, &self.e].map(|n| der::integer(&signed_bytes(n)));
        let mut bits = vec![0];
        bits.extend(der::sequence(&numbers));
        der::sequence(&[
            der::sequence(&[der::RSA.to_vec(), der::NULL.to_vec()]),
            der::tagged(3, &bits),
        ])
    }

    /// The signature of the data's SHA-256.
    pub fn sign(&self, data: &[u8]) -> Result<Vec<u8>, Error> {
        let info = der::sequence(&[
            der::sequence(&[der::SHA256.to_vec(), der::NULL.to_vec()]),
            der::tagged(4, &sha256(data)),
        ]);
        let bits = self.n.len() * 64 - self.n[self.n.len() - 1].leading_zeros() as usize;
        let size = bits.div_ceil(8);
        let mut block = vec![0, 1];
        block.resize(size - info.len() - 1, 0xff);
        block.push(0);
        block.extend(info);
        let block = from_bytes(&block);
        let modulus = Modulus::new(&self.n);
        let signature = modulus.power(&block, &self.d);
        // Nothing wrong leaves this place: it could tell others the key.
        if modulus.power(&signature, &self.e) != block {
            return Err(Error::Key("is damaged".into()));
        }
        Ok(to_bytes(&signature, size))
    }
}

/// Data between lines that say what it is.
pub(crate) fn pem(kind: &str, data: &[u8]) -> String {
    let text = base64(data);
    let mut out = format!("-----BEGIN {kind}-----\n");
    for line in text.as_bytes().chunks(64) {
        out.extend(line.iter().map(|b| char::from(*b)));
        out.push('\n');
    }
    out + &format!("-----END {kind}-----\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_add_up() {
        let a = from_bytes(&[1, 0, 0, 0, 0, 0, 0, 0, 0, 7]);
        assert_eq!(a, [7, 256]);
        assert_eq!(to_bytes(&a, 10), [1, 0, 0, 0, 0, 0, 0, 0, 0, 7]);
        assert_eq!(signed_bytes(&[0x80]), [0, 0x80]);
        assert_eq!(signed_bytes(&[]), [0]);
        assert_eq!(rest(&multiply(&a, &a), &a), []);
        assert_eq!(small_rest(&a, 10), ((256u128 << 64 | 7) % 10) as u64);
        // Fermat: 2^(p-1) = 1 for the prime 2^127 - 1.
        let p = vec![u64::MAX, u64::MAX >> 1];
        let modulus = Modulus::new(&p);
        assert_eq!(modulus.power(&[2], &[u64::MAX - 1, u64::MAX >> 1]), [1]);
        assert_eq!(modulus.power(&[3], &[5]), [243]);
    }

    #[test]
    fn a_new_key_can_be_read_and_signs() {
        let (key, data) = Key::with_bits(1024).unwrap();
        let again = Key::read(&data).unwrap();
        assert!(key.n == again.n && key.d == again.d);
        // Checks itself with the public half.
        assert_eq!(again.sign(b"text").unwrap().len(), 128);
        assert!(Key::read(&data[..100]).is_none());
        let mut damaged = again;
        damaged.d[0] ^= 2;
        assert!(damaged.sign(b"text").is_err());
    }
}
