//! License keys `SVAL-XXXX-XXXX-XXXX`: 11 Crockford base32 data symbols and one check symbol.
//!
//! Each symbol is read as an element of GF(32) (polynomial basis, modulus x^5 + x^2 + 1).
//! A valid key satisfies `sum(d[p] * a^(11 - p)) = 0` over its 12 symbols, where `a` is the
//! primitive element x, so the check symbol (weight a^0 = 1) is the weighted sum of the data.
//! The weights a^11 .. a^0 are distinct and nonzero because `a` has order 31. A substitution
//! at p changes the sum by `w[p] * e` with `e != 0`; swapping unequal neighbours changes it by
//! `(w[p] + w[p + 1]) * (d[p] + d[p + 1])`. Both are products of nonzero field elements, so
//! every single substitution and every adjacent transposition is detected.

use std::fmt;

use rand_core::CryptoRng;
use sha2::{Digest, Sha256};

use crate::Error;

const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const PREFIX: &str = "SVAL";
const SYMBOLS: usize = 12;

/// A license key with a valid check symbol. Holds symbol values 0..32.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LicenseKey([u8; SYMBOLS]);

impl LicenseKey {
    pub fn generate(rng: &mut impl CryptoRng) -> Self {
        let mut symbols = [0u8; SYMBOLS];
        let mut random = [0u8; SYMBOLS - 1];
        rng.fill_bytes(&mut random);
        for (symbol, byte) in symbols.iter_mut().zip(random) {
            *symbol = byte & 0x1f;
        }
        // With the check slot still 0 this is the data part of the sum, which the check
        // symbol (weight 1) must cancel. Addition in GF(32) is xor, so it equals the sum.
        symbols[SYMBOLS - 1] = weighted_sum(&symbols);
        Self(symbols)
    }

    /// Accepts any case, optional hyphens and surrounding whitespace, and reads I and L as 1
    /// and O as 0.
    pub fn parse(input: &str) -> Result<Self, Error> {
        let upper = input.trim().to_ascii_uppercase();
        let body = upper
            .strip_prefix(PREFIX)
            .ok_or(Error::InvalidLicenseKey("must start with SVAL"))?;
        let mut symbols = [0u8; SYMBOLS];
        let mut count = 0;
        for c in body.bytes().filter(|&c| c != b'-') {
            let slot = symbols
                .get_mut(count)
                .ok_or(Error::InvalidLicenseKey("too many symbols"))?;
            *slot = symbol_value(c).ok_or(Error::InvalidLicenseKey("unknown symbol"))?;
            count += 1;
        }
        if count != SYMBOLS {
            return Err(Error::InvalidLicenseKey("too few symbols"));
        }
        if weighted_sum(&symbols) != 0 {
            return Err(Error::InvalidLicenseKey("check symbol does not match"));
        }
        Ok(Self(symbols))
    }

    /// Lowercase hex sha256 of the canonical `SVAL-XXXX-XXXX-XXXX` form. This is the
    /// `license_hash` in entitlements and the value in `revoked_licenses`.
    pub fn hash(&self) -> String {
        let digest = Sha256::digest(self.to_string().as_bytes());
        digest.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

impl fmt::Display for LicenseKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(PREFIX)?;
        for group in self.0.chunks(4) {
            f.write_str("-")?;
            for &symbol in group {
                write!(f, "{}", char::from(ALPHABET[usize::from(symbol)]))?;
            }
        }
        Ok(())
    }
}

impl fmt::Debug for LicenseKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LicenseKey({self})")
    }
}

fn symbol_value(c: u8) -> Option<u8> {
    let c = match c {
        b'I' | b'L' => b'1',
        b'O' => b'0',
        other => other,
    };
    ALPHABET
        .iter()
        .position(|&a| a == c)
        .and_then(|index| u8::try_from(index).ok())
}

/// Horner evaluation of `sum(s[p] * a^(n - 1 - p))` in GF(32).
fn weighted_sum(symbols: &[u8]) -> u8 {
    symbols.iter().fold(0, |acc, &symbol| times_a(acc) ^ symbol)
}

/// Multiplies by the primitive element x modulo x^5 + x^2 + 1.
fn times_a(value: u8) -> u8 {
    let shifted = value << 1;
    if shifted & 0x20 != 0 {
        shifted ^ 0b10_0101
    } else {
        shifted
    }
}
