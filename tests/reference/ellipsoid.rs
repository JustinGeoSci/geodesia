// tests/reference/ellipsoid.rs

//! Ellipsoids: the three constructor forms, derived values against
//! published values, the sphere as an ordinary value, and refusals.
//!
//! The derived semi-minor axes are fixed sequences of IEEE 754
//! operations, so their bit patterns are asserted exactly:
//!
//! - GRS 1980 (EPSG:7019), a = 6378137, 1/f = 298.257222101, derives
//!   b = 6356752.314140356, agreeing with the registry and with Moritz,
//!   "Geodetic Reference System 1980" (b = 6356752.3141 as printed).
//! - WGS 84 (EPSG:7030), a = 6378137, 1/f = 298.257223563, derives
//!   b = 6356752.314245179, agreeing with NIMA TR8350.2 (b = 6356752.3142
//!   as printed).
//! - WGS 72 (EPSG:7043), a = 6378135, 1/f = 298.26, derives
//!   b = 6356750.520016094.

// Floats are compared exactly on purpose. Every expectation is a stored
// value or a fixed sequence of IEEE 754 operations, so it has one bit pattern.
#![allow(clippy::float_cmp)]

use geodesia::{Ellipsoid, ObjectId};

fn id() -> ObjectId {
    ObjectId::epsg(0)
}

fn built(result: Result<Ellipsoid, geodesia::ConstructionError>) -> Ellipsoid {
    match result {
        Ok(e) => e,
        Err(error) => panic!("constructor must accept valid input: {error}"),
    }
}

#[test]
fn ellipsoid_three_constructor_forms_agree() {
    // The same GRS 1980 through all three published forms. from_flattening
    // is given exactly the f that from_inverse_flattening derives (one
    // division), and from_semi_minor is given exactly the b that the
    // canonical form derives, so all three must agree bit-for-bit in a and
    // to documented rounding in f.
    let canonical = built(Ellipsoid::from_inverse_flattening(
        id(),
        6_378_137.0,
        298.257_222_101,
    ));
    let via_f = built(Ellipsoid::from_flattening(
        id(),
        6_378_137.0,
        1.0 / 298.257_222_101,
    ));
    assert_eq!(canonical.flattening(), via_f.flattening());

    let via_b = built(Ellipsoid::from_semi_minor(
        id(),
        6_378_137.0,
        canonical.semi_minor_m(),
    ));
    // f = (a - b)/a reverses b = a*(1 - f) with one subtraction (exact by
    // Sterbenz, since b > a/2) and one division (<= 0.5 ulp) on a value
    // that was itself within about 2 ulp, so the round-tripped f agrees to
    // a few ulp. 1e-12 relative is far above that bound and far below any
    // physical meaning.
    let relative = magnitude(via_b.flattening() - canonical.flattening()) / canonical.flattening();
    assert!(relative < 1e-12, "relative difference {relative}");
}

#[test]
fn ellipsoid_grs80_derived_values_match_their_sources() {
    let e = built(Ellipsoid::from_inverse_flattening(
        id(),
        6_378_137.0,
        298.257_222_101,
    ));
    // b = a*(1 - f) is one subtraction and one multiplication after the
    // construction division, a fixed operation sequence whose f64
    // result is the bit pattern below, which agrees with the registry's
    // derived semi-minor axis for GRS 1980.
    assert_eq!(e.semi_minor_m(), 6_356_752.314_140_356);
    // The division f = 1/(1/f) round-trips exactly for this published
    // value (1/(1/x) == x holds here in f64), so the accessor must return
    // the published inverse flattening bit-for-bit.
    assert_eq!(e.inverse_flattening(), Some(298.257_222_101));
    assert!(!e.is_sphere());
}

#[test]
fn ellipsoid_wgs84_and_wgs72_derived_values_match_their_sources() {
    let wgs84 = built(Ellipsoid::from_inverse_flattening(
        id(),
        6_378_137.0,
        298.257_223_563,
    ));
    assert_eq!(wgs84.semi_minor_m(), 6_356_752.314_245_179);
    assert_eq!(wgs84.inverse_flattening(), Some(298.257_223_563));

    let wgs72 = built(Ellipsoid::from_inverse_flattening(
        id(),
        6_378_135.0,
        298.26,
    ));
    assert_eq!(wgs72.semi_minor_m(), 6_356_750.520_016_094);
    assert_eq!(wgs72.inverse_flattening(), Some(298.26));
}

#[test]
fn ellipsoid_sphere_is_ordinary_everywhere() {
    // f = 0 is a finite, ordinary value, with no special variant and no
    // infinity.
    let s = built(Ellipsoid::sphere(id(), 6_378_137.0));
    assert!(s.is_sphere());
    assert_eq!(s.flattening(), 0.0);
    assert_eq!(s.semi_minor_m(), s.semi_major_m());
    // The sphere's 1/f answer is None, never infinity.
    assert_eq!(s.inverse_flattening(), None);

    // The same sphere through the other forms.
    let via_f = built(Ellipsoid::from_flattening(id(), 6_378_137.0, 0.0));
    assert!(via_f.is_sphere());
    let via_b = built(Ellipsoid::from_semi_minor(id(), 6_378_137.0, 6_378_137.0));
    assert!(via_b.is_sphere());
}

#[test]
fn ellipsoid_non_finite_inputs_are_refused() {
    assert!(Ellipsoid::from_flattening(id(), f64::NAN, 0.003).is_err());
    assert!(Ellipsoid::from_flattening(id(), 6_378_137.0, f64::NAN).is_err());
    assert!(Ellipsoid::from_inverse_flattening(id(), 6_378_137.0, f64::INFINITY).is_err());
    assert!(Ellipsoid::from_semi_minor(id(), 6_378_137.0, f64::NEG_INFINITY).is_err());
    assert!(Ellipsoid::sphere(id(), f64::NAN).is_err());
}

#[test]
fn ellipsoid_domain_violations_are_refused() {
    // a <= 0
    assert!(Ellipsoid::from_flattening(id(), 0.0, 0.003).is_err());
    assert!(Ellipsoid::sphere(id(), -1.0).is_err());
    // f outside [0, 1)
    assert!(Ellipsoid::from_flattening(id(), 6_378_137.0, -0.001).is_err());
    assert!(Ellipsoid::from_flattening(id(), 6_378_137.0, 1.0).is_err());
    // 1/f <= 1 (would mean f >= 1)
    assert!(Ellipsoid::from_inverse_flattening(id(), 6_378_137.0, 1.0).is_err());
    assert!(Ellipsoid::from_inverse_flattening(id(), 6_378_137.0, 0.5).is_err());
    // b > a
    assert!(Ellipsoid::from_semi_minor(id(), 6_378_137.0, 6_378_138.0).is_err());
    // b <= 0
    assert!(Ellipsoid::from_semi_minor(id(), 6_378_137.0, 0.0).is_err());
}

#[test]
fn ellipsoid_identity_rides_with_the_values() {
    let e = built(Ellipsoid::from_inverse_flattening(
        ObjectId::epsg(7019),
        6_378_137.0,
        298.257_222_101,
    ));
    assert_eq!(e.id(), &ObjectId::epsg(7019));
}

/// The magnitude of `x`: its sign bit cleared, exact, and bit for bit
/// equal to `f64::abs` (which the crate lint refuses).
fn magnitude(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0x7FFF_FFFF_FFFF_FFFF)
}
