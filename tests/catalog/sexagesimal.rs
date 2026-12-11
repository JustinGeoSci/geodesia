// tests/catalog/sexagesimal.rs

//! The sexagesimal decoder: boundary values against an exact rational
//! oracle, the sign rule, every malformed form, and the range refusals.
//!
//! The oracle computes the exact decimal expansion of the value's
//! rational N / Q by digit-at-a-time long division and parses it with the
//! standard library's correctly rounded `f64` parser, a method
//! independent of the engine's binary long division. 120 significant
//! digits decide the rounding exactly here: the value's denominator
//! carries a factor of nine (so it is never exactly halfway between two
//! doubles), every reachable value is a normal number above 1e-38, and
//! the truncation error at 120 significant digits sits far below the
//! distance from any halfway point.

use geodesia::{Packing, SexagesimalError, decode_sexagesimal};

/// The exact rational of a packed text, by the packing's definition,
/// derived independently of the engine (digit groups into integers).
fn rational(text: &str, packing: Packing) -> (bool, u128, u128) {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (integer, fraction) = match rest.split_once('.') {
        Some((integer, fraction)) => (integer, fraction),
        None => (rest, ""),
    };
    let digit = |b: Option<u8>| u128::from(b.map_or(b'0', |b| b) - b'0');
    let bytes = fraction.as_bytes();
    let group_digits = match packing {
        Packing::Dms => 4,
        Packing::Dm => 2,
        _ => panic!("the oracle covers the two published packings"),
    };
    let rest_digits = bytes.len().saturating_sub(group_digits);
    let scale = 10_u128.pow(u32::try_from(rest_digits).unwrap_or_else(|_| panic!("short")));
    let rest_value = if rest_digits > 0 {
        fraction[group_digits..]
            .parse::<u128>()
            .unwrap_or_else(|error| panic!("rest digits: {error}"))
    } else {
        0
    };
    let whole: u128 = if integer.is_empty() {
        panic!("the oracle needs integer digits")
    } else {
        integer
            .parse()
            .unwrap_or_else(|error| panic!("integer digits: {error}"))
    };
    match packing {
        Packing::Dms => {
            let minutes = digit(bytes.first().copied()) * 10 + digit(bytes.get(1).copied());
            let seconds = digit(bytes.get(2).copied()) * 10 + digit(bytes.get(3).copied());
            let numerator = (whole * 3600 + minutes * 60 + seconds) * scale + rest_value;
            (negative, numerator, 3600 * scale)
        }
        Packing::Dm => {
            let minutes = digit(bytes.first().copied()) * 10 + digit(bytes.get(1).copied());
            let numerator = (whole * 60 + minutes) * scale + rest_value;
            (negative, numerator, 60 * scale)
        }
        _ => panic!("the oracle covers the two published packings"),
    }
}

/// The correctly rounded `f64` of a rational, through its decimal
/// expansion and the standard library's parser.
fn oracle(negative: bool, numerator: u128, denominator: u128) -> f64 {
    if numerator == 0 {
        return if negative { -0.0 } else { 0.0 };
    }
    // Long division, 120 significant digits, with the decimal exponent.
    let mut digits = String::new();
    let mut remainder = numerator % denominator;
    let integer = numerator / denominator;
    let mut exponent: i32 = 0;
    if integer > 0 {
        digits.push_str(&integer.to_string());
        exponent = i32::try_from(digits.len()).unwrap_or_else(|_| panic!("length"));
    } else {
        // Skip leading zeros of the fraction, tracking the exponent.
        while remainder * 10 < denominator {
            remainder *= 10;
            exponent -= 1;
        }
    }
    while digits.len() < 120 {
        remainder *= 10;
        let digit = remainder / denominator;
        remainder %= denominator;
        digits.push(char::from(
            b'0' + u8::try_from(digit).unwrap_or_else(|_| panic!("digit")),
        ));
    }
    let text = format!(
        "{}0.{}e{}",
        if negative { "-" } else { "" },
        digits,
        exponent
    );
    text.parse()
        .unwrap_or_else(|error| panic!("the oracle text must parse: {error}"))
}

fn assert_decodes(text: &str, packing: Packing) {
    let decoded = match decode_sexagesimal(text, packing) {
        Ok(value) => value,
        Err(error) => panic!("{text} must decode: {error}"),
    };
    let (negative, numerator, denominator) = rational(text, packing);
    let expected = oracle(negative, numerator, denominator);
    assert_eq!(
        decoded.to_bits(),
        expected.to_bits(),
        "{text}: decoded {decoded:e}, oracle {expected:e}"
    );
}

#[test]
fn sexagesimal_boundary_values_match_the_oracle() {
    // The GIGS guide's own boundary illustrations and their neighbors:
    // whole minutes, almost-sixty seconds, exact zeros, short fractions.
    for text in [
        "45.30",            // 45 degrees 30 minutes exactly (45.5, exact in binary)
        "45.5959",          // 45 degrees 59 minutes 59 seconds
        "45.0000",          // 45 degrees exactly
        "45.00",            // the short form of the same
        "45",               // no fraction at all
        "0.0030",           // 30 seconds
        "0.3000",           // 30 minutes
        "2.2014025",        // 2 degrees 20 minutes 14.025 seconds
        "35.202916",        // a GN-style worked value: 35 degrees 20 minutes 29.16 seconds
        "139.441762",       // 139 degrees 44 minutes 17.62 seconds
        "0.0000001",        // a tiny fractional second
        "89.5959999999999", // long fractional seconds
    ] {
        assert_decodes(text, Packing::Dms);
    }
    for text in ["45.30", "45.305", "0.59", "12.0", "12"] {
        assert_decodes(text, Packing::Dm);
    }
}

#[test]
fn sexagesimal_sign_applies_to_the_whole_value() {
    let positive = match decode_sexagesimal("2.2014025", Packing::Dms) {
        Ok(value) => value,
        Err(error) => panic!("the value must decode: {error}"),
    };
    let negative = match decode_sexagesimal("-2.2014025", Packing::Dms) {
        Ok(value) => value,
        Err(error) => panic!("the value must decode: {error}"),
    };
    assert_eq!((-positive).to_bits(), negative.to_bits());
    assert_decodes("-45.3030", Packing::Dms);
}

#[test]
fn sexagesimal_exact_values_decode_exactly() {
    // 45 degrees 30 minutes is exactly 45.5 degrees, representable, so
    // the one rounding returns it exactly; likewise whole degrees.
    let cases: [(&str, f64); 3] = [("45.30", 45.5), ("45.0000", 45.0), ("-45.30", -45.5)];
    for (text, expected) in cases {
        let decoded = match decode_sexagesimal(text, Packing::Dms) {
            Ok(value) => value,
            Err(error) => panic!("{text} must decode: {error}"),
        };
        assert_eq!(decoded.to_bits(), expected.to_bits(), "{text}");
    }
    // Reading the packing as decimal degrees is the classic misread, off
    // by kilometers: 45.3030 is 45 degrees 30 minutes 30 seconds.
    let packed = match decode_sexagesimal("45.3030", Packing::Dms) {
        Ok(value) => value,
        Err(error) => panic!("the value must decode: {error}"),
    };
    let unpacked = 45.0 + 30.0 / 60.0 + 30.0 / 3600.0;
    assert!(
        crate::common::magnitude(packed - unpacked) < 1e-12,
        "45.3030 is 45 degrees 30 minutes 30 seconds, not 45.303 degrees"
    );
}

#[test]
fn sexagesimal_minutes_and_seconds_out_of_range_are_refused() {
    assert_eq!(
        decode_sexagesimal("45.60", Packing::Dms),
        Err(SexagesimalError::MinutesOutOfRange)
    );
    assert_eq!(
        decode_sexagesimal("45.2960", Packing::Dms),
        Err(SexagesimalError::SecondsOutOfRange)
    );
    assert_eq!(
        decode_sexagesimal("45.99", Packing::Dm),
        Err(SexagesimalError::MinutesOutOfRange)
    );
    // 59 everywhere stays in range.
    assert_decodes("45.5959", Packing::Dms);
}

#[test]
fn sexagesimal_malformed_forms_are_refused() {
    for text in [
        "",        // empty
        "-",       // sign alone
        ".",       // point alone
        "45.",     // point without fraction digits
        ".30",     // fraction without integer digits
        "4 5.30",  // an inner space
        "45.30.1", // two points
        "45,30",   // a comma
        "4e1.30",  // an exponent (the registry states these fields plain)
        "45.3e1",  // an exponent in the fraction
        "+45.30",  // an explicit plus (the grammar admits '-' alone)
        "45.-30",  // a sign inside
    ] {
        assert_eq!(
            decode_sexagesimal(text, Packing::Dms),
            Err(SexagesimalError::Malformed),
            "{text:?} must be malformed"
        );
    }
    // Digit counts beyond the decoder's integers refuse rather than wrap.
    let long = format!("45.3030{}", "9".repeat(60));
    assert_eq!(
        decode_sexagesimal(&long, Packing::Dms),
        Err(SexagesimalError::Malformed)
    );
}

#[test]
fn sexagesimal_sweep_matches_the_oracle() {
    // A structured sweep: every minute and second boundary digit pair,
    // with and without fractional seconds, in both signs.
    for degrees in [0, 1, 45, 179, 359] {
        for minutes in [0, 1, 29, 59] {
            for seconds in [0, 9, 30, 59] {
                for fraction in ["", "5", "25", "999"] {
                    let text = format!("{degrees}.{minutes:02}{seconds:02}{fraction}");
                    assert_decodes(&text, Packing::Dms);
                    let negative = format!("-{text}");
                    assert_decodes(&negative, Packing::Dms);
                }
            }
        }
    }
}
