// src/unit/sexagesimal.rs

//! The sexagesimal decoder.
//!
//! The registry's sexagesimal pseudo-units pack sexagesimal degrees into
//! one numeric field: DDD.MMSSsss (degree, minute, second with decimal
//! fraction) and DDD.MMm (degree, minute with decimal fraction). Reading
//! such a field as decimal degrees misreads 45.3030 as 45.303 degrees
//! rather than 45 degrees 30 minutes 30 seconds, about 23 km of latitude,
//! which is why one decoder exists and every consumer goes through it.
//!
//! The decoder works on the decimal digits, never on a binary `f64`.
//! The digit groups become one exact rational N / Q over integers, and
//! one correctly rounded binary division turns it into the nearest `f64`,
//! so the result rounds exactly once. The sign applies to the whole value.

use core::fmt;

// ===========================================================================
// Vocabulary
// ===========================================================================

/// The registry's packed sexagesimal representations.
///
/// Non-exhaustive: further packings may be added. Treat an unrecognized
/// variant as a packing you cannot decode. Refuse, never read the digits
/// as decimal degrees.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Packing {
    /// Sexagesimal DMS, DDD.MMSSsss (EPSG:9110).
    Dms,
    /// Sexagesimal DM, DDD.MMm (EPSG:9111).
    Dm,
}

/// A sexagesimal text's typed refusal.
///
/// Non-exhaustive: further reasons may be added. Treat an unrecognized
/// variant as a refusal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum SexagesimalError {
    /// The text is not plain decimal digits (the D82 grammar with no
    /// exponent), or its digits exceed what the decoder's integers hold.
    Malformed,
    /// The minutes group is 60 or more.
    MinutesOutOfRange,
    /// The seconds group is 60 or more.
    SecondsOutOfRange,
}

impl fmt::Display for SexagesimalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SexagesimalError::Malformed => "malformed sexagesimal text",
            SexagesimalError::MinutesOutOfRange => "sexagesimal minutes must be below 60",
            SexagesimalError::SecondsOutOfRange => "sexagesimal seconds must be below 60",
        })
    }
}

impl core::error::Error for SexagesimalError {}

// ===========================================================================
// Decoding
// ===========================================================================

/// Decodes a packed sexagesimal value from its decimal text into degrees.
///
/// The text must be plain digits with an optional sign and an optional
/// fraction (an exponent is refused; the registry states these fields
/// without one). The fractional digits are read by the packing: for
/// [`Packing::Dms`], two minute digits, two second digits, and any rest
/// as the seconds' decimal fraction (the group is padded with trailing
/// zeros when shorter); for [`Packing::Dm`], two minute digits and any
/// rest as the minutes' decimal fraction. The sign applies to the whole
/// value.
///
/// The value becomes one exact rational over integers and is rounded to
/// `f64` exactly once, to nearest with ties to even.
///
/// # Errors
///
/// - [`SexagesimalError::Malformed`] for text outside the grammar, or
///   whose digit count overflows the decoder's 128-bit integers.
/// - [`SexagesimalError::MinutesOutOfRange`] when the minutes group is 60
///   or more.
/// - [`SexagesimalError::SecondsOutOfRange`] when the seconds group is 60
///   or more.
pub fn decode_sexagesimal(digits: &str, packing: Packing) -> Result<f64, SexagesimalError> {
    let (negative, integer, fraction) = split_text(digits)?;
    let whole = parse_group(integer)?;
    let (numerator, denominator) = match packing {
        Packing::Dms => dms_rational(whole, fraction)?,
        Packing::Dm => dm_rational(whole, fraction)?,
    };
    // The division's doubling steps need one spare bit above the divisor.
    if denominator.leading_zeros() == 0 {
        return Err(SexagesimalError::Malformed);
    }
    let magnitude = divide_rounded(numerator, denominator);
    Ok(if negative { -magnitude } else { magnitude })
}

/// Splits the text into sign, integer digits, and fraction digits,
/// refusing anything outside plain sign-digits-point-digits.
fn split_text(text: &str) -> Result<(bool, &[u8], &[u8]), SexagesimalError> {
    let bytes = text.as_bytes();
    let (negative, rest) = match bytes.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, bytes),
    };
    let point = rest.iter().position(|&b| b == b'.');
    let (integer, fraction) = match point {
        Some(index) => (&rest[..index], &rest[index + 1..]),
        None => (rest, &rest[rest.len()..]),
    };
    if integer.is_empty() || (point.is_some() && fraction.is_empty()) {
        return Err(SexagesimalError::Malformed);
    }
    if !integer.iter().chain(fraction).all(u8::is_ascii_digit) {
        return Err(SexagesimalError::Malformed);
    }
    Ok((negative, integer, fraction))
}

/// Parses a digit group into a u128, refusing overflow.
fn parse_group(digits: &[u8]) -> Result<u128, SexagesimalError> {
    let mut value: u128 = 0;
    for &digit in digits {
        value = value
            .checked_mul(10)
            .and_then(|v| v.checked_add(u128::from(digit - b'0')))
            .ok_or(SexagesimalError::Malformed)?;
    }
    Ok(value)
}

/// Ten to the `k`, refusing overflow.
fn pow10(k: usize) -> Result<u128, SexagesimalError> {
    let mut value: u128 = 1;
    for _ in 0..k {
        value = value.checked_mul(10).ok_or(SexagesimalError::Malformed)?;
    }
    Ok(value)
}

/// A two-digit group read from the front of the fraction, padded with
/// trailing zeros where the fraction is shorter.
fn two_digits(fraction: &[u8], offset: usize) -> u128 {
    let digit = |index: usize| u128::from(fraction.get(index).map_or(b'0', |&b| b) - b'0');
    digit(offset) * 10 + digit(offset + 1)
}

/// The exact rational of a DMS text: degrees, two minute digits, two
/// second digits, and the rest as the seconds' fraction, so the value is
/// (D 3600 + MM 60 + SS) 10^k + F over 3600 10^k.
fn dms_rational(degrees: u128, fraction: &[u8]) -> Result<(u128, u128), SexagesimalError> {
    let minutes = two_digits(fraction, 0);
    let seconds = two_digits(fraction, 2);
    if minutes >= 60 {
        return Err(SexagesimalError::MinutesOutOfRange);
    }
    if seconds >= 60 {
        return Err(SexagesimalError::SecondsOutOfRange);
    }
    let rest = if fraction.len() > 4 {
        &fraction[4..]
    } else {
        &[]
    };
    let scale = pow10(rest.len())?;
    let rest_value = parse_group(rest)?;
    let whole_seconds = degrees
        .checked_mul(3600)
        .and_then(|v| v.checked_add(minutes * 60 + seconds))
        .ok_or(SexagesimalError::Malformed)?;
    let numerator = whole_seconds
        .checked_mul(scale)
        .and_then(|v| v.checked_add(rest_value))
        .ok_or(SexagesimalError::Malformed)?;
    let denominator = scale.checked_mul(3600).ok_or(SexagesimalError::Malformed)?;
    Ok((numerator, denominator))
}

/// The exact rational of a DM text: degrees, two minute digits, and the
/// rest as the minutes' fraction, so the value is
/// (D 60 + MM) 10^k + F over 60 10^k.
fn dm_rational(degrees: u128, fraction: &[u8]) -> Result<(u128, u128), SexagesimalError> {
    let minutes = two_digits(fraction, 0);
    if minutes >= 60 {
        return Err(SexagesimalError::MinutesOutOfRange);
    }
    let rest = if fraction.len() > 2 {
        &fraction[2..]
    } else {
        &[]
    };
    let scale = pow10(rest.len())?;
    let rest_value = parse_group(rest)?;
    let whole_minutes = degrees
        .checked_mul(60)
        .and_then(|v| v.checked_add(minutes))
        .ok_or(SexagesimalError::Malformed)?;
    let numerator = whole_minutes
        .checked_mul(scale)
        .and_then(|v| v.checked_add(rest_value))
        .ok_or(SexagesimalError::Malformed)?;
    let denominator = scale.checked_mul(60).ok_or(SexagesimalError::Malformed)?;
    Ok((numerator, denominator))
}

// ===========================================================================
// Correctly rounded rational-to-f64 division
// ===========================================================================

/// # The division rounds exactly once, to nearest with ties to even
///
/// The quotient's leading bit is located by overflow-safe shifted
/// comparison, then 54 quotient bits are produced by binary long division
/// (each step compares the running remainder with the divisor and keeps
/// the difference, which stays below the divisor, so no shift can
/// overflow). The 54th bit is the round bit and the remaining remainder
/// is the sticky bit; round to nearest, ties to even, is applied on those
/// two facts, which is the IEEE 754 rule, so the result is the nearest
/// `f64` to the exact rational.
///
/// # Every reachable quotient is a normal number
///
/// The denominator is 3600 or 60 times a power of ten that fits u128, so
/// the quotient is at least 1 / (3600 x 10^34), about 2.8e-38, and at
/// most `u128::MAX` / 60, about 5.7e36: both well inside the normal `f64`
/// range, so the exponent assembly below cannot reach a subnormal or an
/// infinity. A zero numerator returns zero before the division.
fn divide_rounded(numerator: u128, denominator: u128) -> f64 {
    if numerator == 0 {
        return 0.0;
    }
    // The exponent of the quotient's leading bit: the largest l with
    // (denominator << l) <= numerator, or, below one, the negated count
    // of doublings that bring the numerator up to the denominator.
    let mut exponent: i32 = 0;
    let mut division = Division {
        remainder: numerator,
        denominator,
        position: 0,
    };
    if numerator >= denominator {
        while shifted_at_most(denominator, exponent + 1, numerator) {
            exponent += 1;
        }
        division.remainder -= denominator << exponent;
        division.position = exponent;
    } else {
        while division.remainder < denominator {
            division.remainder <<= 1;
            exponent -= 1;
        }
        division.remainder -= denominator;
    }
    // 52 more bits after the implied leading one, then the round bit; the
    // rule is round to nearest, ties to even, on the round bit and the
    // sticky fact.
    let mut mantissa: u64 = 1;
    for _ in 0..52 {
        mantissa = (mantissa << 1) | u64::from(division.next_bit());
    }
    let round = division.next_bit();
    let sticky = division.remainder != 0;
    if round && (sticky || (mantissa & 1) == 1) {
        mantissa += 1;
        if mantissa == (1 << 53) {
            mantissa >>= 1;
            exponent += 1;
        }
    }
    // Assemble the normal number: the mantissa holds the implied leading
    // one and 52 fraction bits, and the value is mantissa x 2^(exponent
    // minus 52).
    let biased = 1023 + i64::from(exponent);
    debug_assert!((1..=2046).contains(&biased), "quotient is normal by range");
    #[allow(clippy::cast_sign_loss)]
    let bits = ((biased as u64) << 52) | (mantissa & ((1 << 52) - 1));
    f64::from_bits(bits)
}

/// The running state of the binary long division: the remainder, the
/// divisor, and how many integer bit positions remain unconsumed. Each
/// step's subtraction keeps the remainder below the divisor at the
/// current position, so no shift here can overflow while the divisor
/// stays below 2^127, which the rational constructors guarantee.
struct Division {
    remainder: u128,
    denominator: u128,
    position: i32,
}

impl Division {
    /// The next quotient bit, most significant first.
    fn next_bit(&mut self) -> bool {
        if self.position > 0 {
            self.position -= 1;
            let set = shifted_at_most(self.denominator, self.position, self.remainder);
            if set {
                self.remainder -= self.denominator << self.position;
            }
            set
        } else {
            self.remainder <<= 1;
            let set = self.remainder >= self.denominator;
            if set {
                self.remainder -= self.denominator;
            }
            set
        }
    }
}

/// Whether `(value << shift) <= limit`, with a shift that would overflow
/// u128 treated as exceeding every limit.
fn shifted_at_most(value: u128, shift: i32, limit: u128) -> bool {
    let Ok(shift) = u32::try_from(shift) else {
        return false;
    };
    if shift >= 128 || value.leading_zeros() < shift {
        return false;
    }
    (value << shift) <= limit
}
