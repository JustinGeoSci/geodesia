// src/methods/mercator.rs

//! The Mercator kernels, variant A with its closed-form series inverse
//! and the Popular Visualisation Pseudo Mercator spherical forms, with
//! the typed pole refusal both share.

// ===========================================================================
// Mercator projections, variant A (EPSG:9804) and the Popular
// Visualisation Pseudo Mercator (EPSG:1024).
//
// Formulas and coefficients verbatim from EPSG Guidance Note 7-2 (IOGP
// Report 373-07-2, July 2026 edition, sections 3.5.1 and 3.5.1.2),
// cross-checked against the registry's method renderings:
//
// Mercator (variant A), with e the first eccentricity and ko the scale
// factor at the natural origin (the latitude of natural origin is
// mandatory zero and unused):
//   E = FE + a ko (lon - lonO)
//   N = FN + a ko ln{ tan(pi/4 + lat/2) [(1 - e sin lat)/(1 + e sin lat)]^(e/2) }
// and the reverse, a closed-form series:
//   t   = exp((FN - N) / (a ko))
//   chi = pi/2 - 2 arctan(t)
//   lat = chi + (e^2/2 + 5 e^4/24 + e^6/12 + 13 e^8/360)      sin(2 chi)
//             + (7 e^4/48 + 29 e^6/240 + 811 e^8/11520)       sin(4 chi)
//             + (7 e^6/120 + 81 e^8/1120)                     sin(6 chi)
//             + (4279 e^8/161280)                             sin(8 chi)
//   lon = (E - FE) / (a ko) + lonO
//
// Popular Visualisation Pseudo Mercator: the spherical formulas with
// the sphere radius taken as the ellipsoid's semi-major axis, by the
// method's own definition:
//   E = FE + R (lon - lonO)
//   N = FN + R ln(tan(pi/4 + lat/2))
// and the reverse, closed-form and exact:
//   D   = -(N - FN) / R
//   lat = pi/2 - 2 arctan(exp(D))
//   lon = (E - FE) / R + lonO
//
// # The psi evaluation form (D62, P8)
//
// The forward northing's logarithm is evaluated as
//   psi = asinh(tan lat) - e atanh(e sin lat)
// through the shared isometric-latitude function, the same expression
// the Transverse Mercator evaluates as its Q. This is the same function
// as the note's statement, by two identities, each step elementary and
// valid on the open domain |lat| < pi/2:
//
// Identity 1: ln tan(pi/4 + lat/2) = asinh(tan lat).
//   1. tan(pi/4 + lat/2) = (1 + tan(lat/2)) / (1 - tan(lat/2)), the
//      tangent addition formula with tan(pi/4) = 1.
//   2. Multiplying numerator and denominator by cos(lat/2):
//      (cos(lat/2) + sin(lat/2)) / (cos(lat/2) - sin(lat/2)).
//   3. Multiplying both by (cos(lat/2) + sin(lat/2)): the numerator
//      becomes 1 + sin lat (the Pythagorean and double-angle
//      identities), the denominator cos^2 - sin^2 = cos lat, so the
//      whole is (1 + sin lat) / cos lat = tan lat + 1/cos lat.
//   4. On |lat| < pi/2 the secant is positive, so 1/cos lat =
//      sqrt(1 + tan^2 lat), and the whole is
//      tan lat + sqrt(tan^2 lat + 1).
//   5. ln(y + sqrt(y^2 + 1)) is the definition of asinh(y); with
//      y = tan lat, ln tan(pi/4 + lat/2) = asinh(tan lat).
//
// Identity 2: ln [(1 - e sin lat)/(1 + e sin lat)]^(e/2)
//             = -e atanh(e sin lat).
//   1. The logarithm of the power is (e/2) ln((1 - x)/(1 + x)) with
//      x = e sin lat, |x| <= e < 1.
//   2. atanh(x) = (1/2) ln((1 + x)/(1 - x)) on |x| < 1, so
//      ln((1 - x)/(1 + x)) = -2 atanh(x).
//   3. Together: (e/2)(-2 atanh(x)) = -e atanh(e sin lat).
//
// The sum of the two is psi, and exp and ln are strictly monotone, so
// the forward northing FN + a ko psi is the note's own function in a
// different evaluation form. The worked example reproduces under it,
// and against a high-precision reference it is at least as accurate as
// the literal form everywhere.
//
// # Domain: the open interval between the poles
//
// Both forward formulas are singular at the poles, where ln tan(pi/4 +
// lat/2) grows without bound as |lat| approaches 90 degrees. The
// documented domain is |lat| < 90 degrees, and a latitude at or beyond
// a pole is a typed refusal before any arithmetic runs. The executor's
// finiteness invariant remains the backstop, never the primary catch.
// Floating point would not catch the exact pole on its own. tan at the
// rounded pi/2 is a large finite number, so an unguarded kernel would
// return a plausible-looking northing for the pole, the silent wrong
// answer this refusal exists to prevent. Near-pole latitudes are
// in-domain and produce correct, enormous northings.
//
// Two bounds are deliberately absent. The web tiling convention cuts
// Web Mercator display at 85.06 degrees, a property of square tiles,
// not of the EPSG method, so no such bound exists here. The registry's
// own formula note advises that the N formula "should not be used
// poleward of 88 degrees", a numerical caution this implementation
// documents rather than enforces, because the method's stated domain
// does not exclude those latitudes and the computed northings there are
// finite and correct for the formulas.
//
// # Series truncation accuracy of the variant-A inverse, measured
//
// The chi-to-lat series carries terms through e^8, and the omitted terms
// are of order e^10. Rather than estimating their coefficients, the
// truncation function itself is measured. The isometric latitude is
// numerically invertible to machine precision (Newton on the forward
// conformal factor, whose derivative is (1 - e^2) / ((1 - e^2 sin^2 lat)
// cos lat)), so the series can be compared against the exact inverse over
// the whole open latitude domain. Swept at 200,000 points (f64), the
// maximum error is 1.96e-12 rad, about 1.12e-10 degree or 0.0125 mm of
// ground, for eccentricities up to WGS 84's (e^2 = 0.0066944; Bessel 1841
// measures marginally lower). The worst error sits near 13 degrees of
// conformal latitude and vanishes toward the equator and the poles, where
// the sine terms go to zero. The characterization test re-runs the sweep
// (20,000 points per ellipsoid) against the engine's own inverse and
// arithmetic, measuring 1.951e-12 rad on WGS 84. The round-trip test
// asserts 2.0e-10 degree, the measured ceiling plus headroom far above
// the f64 rounding contribution and far below the next decade.
//
// # The admitted eccentricity range and its ceiling function
//
// The error scales as K(e) e^10: swept across eccentricities
// (40,000 points each), K measures 0.145 at the Earth
// range, 0.147 at e = 0.1414, 0.149 at e = 0.2, and keeps growing
// (0.31 by e = 0.8), while the exact-inversion probe itself leaves
// f64's usable range near e = 0.9, so the full 0 <= e < 1 that
// ellipsoid validation admits cannot be characterized. Construction
// therefore refuses eccentricities above 0.12, and over the admitted
// range the asserted ceiling is
//
//   C(e) = 0.15 e^10 rad
//
// whose constant bounds the measured K of 0.145 to 0.147 on [0, 0.15]
// with margin. The ceiling is a statement in radians; multiplied by the
// semi-major axis it gives ground distance, for example about 0.6 mm at
// the e = 0.12 endpoint on an Earth-sized ellipsoid. The
// characterization test sweeps C(e) at the WGS 84 eccentricity and at
// the endpoint; the constructor's comment records why 0.12 is the
// bound.
// ===========================================================================

use crate::math;
use crate::method::{MercatorAParams, ProjectionDirection, WebMercatorParams};
use crate::methods::KernelRefusal;

/// Reduces a longitude difference onto the circle, into the half-open
/// interval (-180, 180] degrees. Two meridians have one angular separation,
/// so a point 200 degrees west of the natural origin is 160 degrees east of
/// it, and the conformance data (GIGS 5111, transect B, which spans the
/// antimeridian relative to the origin) publishes the grid values of the
/// reduced difference. The positive side keeps 180, so the antimeridian
/// itself projects to the positive edge of the grid.
pub(crate) fn wrap_degrees(difference: f64) -> f64 {
    -(crate::math::exact::rem_euclid(-difference + 540.0, 360.0) - 180.0)
}

/// The shared pole refusal. Both forward formulas are singular at the
/// poles, and a value beyond them is not a latitude.
const POLE_DETAIL: &str = "the projection is singular at the poles; latitudes must lie in the open interval between \
     -90 and 90 degrees";

fn refuse_at_or_beyond_pole(latitude_deg: f64) -> Result<(), KernelRefusal> {
    if crate::math::exact::fabs(latitude_deg) >= 90.0 {
        return Err(KernelRefusal::OutOfDomain {
            detail: POLE_DETAIL,
        });
    }
    Ok(())
}

/// # The Mercator forwards' isometric latitude, through the colatitude near the pole
///
/// Both forwards need psi(lat) = asinh(tan lat) - e atanh(e sin lat), and both
/// are dominated near the pole by psi's unbounded derivative, sec lat. An
/// evaluation that converts the latitude itself to radians hands that
/// derivative the conversion's rounding, which costs about 1.3e-7 m of northing
/// divided by the colatitude in degrees. This function removes that term by
/// evaluating through the colatitude d = 90 - |lat| degrees when |lat| >= 45,
/// passing (1 / tan d, cos d) to the shared `isometric_from_trig`. Below 45
/// degrees it passes (tan lat, sin lat) at the latitude in radians. The sign is
/// applied outside the shared helper either way.
///
/// # The subtraction 90 - |lat| is exact, by Sterbenz's lemma
///
/// For 45 <= |lat| <= 90 the two operands satisfy |lat| <= 90 <= 2
/// |lat|, so Sterbenz's lemma makes the floating-point subtraction 90 -
/// |lat| exact. This means d is the true colatitude of the given
/// latitude, in degrees, with no rounding at all. The branch condition
/// |lat| >= 45 is exactly the lemma's hypothesis. The caller has already
/// refused |lat| >= 90, so d > 0 strictly. The smallest reachable d is
/// one ulp of 90 (1.4e-14 degrees), whose radian value is far above
/// underflow and whose cotangent (about 4e15) is far inside asinh's
/// well-conditioned range.
///
/// # The colatitude arguments evaluate the same function, exactly
///
/// With lat = 90 degrees - d, the cofunction identities give tan lat =
/// cos d / sin d = 1 / tan d and sin lat = cos d, both exact statements
/// about real numbers, so psi(lat) = asinh(1 / tan d) - e atanh(e cos
/// d). The definition is unchanged and only the evaluation form differs
/// (P8). What the form buys is conditioning. d is exact,
/// `d.to_radians()` has one relative rounding, and psi's sensitivity to
/// the colatitude in radians is d(psi)/dd = -1/sin d plus a term
/// bounded by e^2, so the conversion rounding enters psi multiplied by
/// (`d_rad` / sin `d_rad`), at most 1.1107 over the branch (its value
/// at d = 45 degrees), instead of by sec lat, unbounded. The remaining
/// error is final rounding, a few units in the last place of the
/// northing on the whole branch, with the derived bound asserted point
/// by point in the comparison suite.
///
/// # The sign applied outside is the bit the signed form produces
///
/// psi is odd. Below 45 degrees the math module's tested odd symmetries
/// (tan, sin, asinh, atanh are odd bit for bit) carry the sign through
/// each call, and IEEE 754 negation is exact with round-to-nearest
/// symmetric under it, so computing on |lat| and applying the sign
/// afterward reproduces the signed evaluation's bits; on the colatitude
/// branch the magnitude path is the definition. `copysign` rather than
/// a multiplication, so a zero latitude keeps an exactly zero psi.
fn isometric_psi(lat_deg: f64, e: f64) -> f64 {
    let magnitude = crate::math::exact::fabs(lat_deg);
    let psi = if magnitude >= 45.0 {
        let d = (90.0 - magnitude).to_radians();
        super::isometric_from_trig(1.0 / math::tan(d), math::cos(d), e)
    } else {
        let lat = magnitude.to_radians();
        super::isometric_from_trig(math::tan(lat), math::sin(lat), e)
    };
    crate::math::exact::copysign(psi, lat_deg)
}

/// Mercator (variant A), both directions per the step's declared
/// direction. Points are (lon deg, lat deg) against (easting m,
/// northing m); the third component is never read and returned as
/// given.
pub(crate) fn apply_variant_a(
    params: &MercatorAParams,
    p: [f64; 3],
) -> Result<[f64; 3], KernelRefusal> {
    let a_ko = params.semi_major_m() * params.scale_factor();
    let e = params.eccentricity();
    let lon_origin = params.longitude_of_origin_deg();
    match params.direction() {
        ProjectionDirection::GeographicToProjected => {
            let (lon_deg, lat_deg) = (p[0], p[1]);
            refuse_at_or_beyond_pole(lat_deg)?;
            // The note's logarithm, evaluated through the shared
            // isometric latitude (D62, P8). psi = asinh(tan lat)
            // - e atanh(e sin lat) is the same function as
            // ln{tan(pi/4 + lat/2) [(1 - e sin lat)/(1 + e sin lat)]^(e/2)},
            // by the two identities proven in the module header
            // (# The psi evaluation form); the worked example and the
            // whole-domain sweep against the exact inverse hold under
            // this form. From 45 degrees poleward the
            // evaluation runs through the exact colatitude; proofs and
            // bounds at `isometric_psi`.
            let psi = isometric_psi(lat_deg, e);
            let easting =
                params.false_easting_m() + a_ko * wrap_degrees(lon_deg - lon_origin).to_radians();
            let northing = params.false_northing_m() + a_ko * psi;
            Ok([easting, northing, p[2]])
        }
        ProjectionDirection::ProjectedToGeographic => {
            let (easting, northing) = (p[0], p[1]);
            let t = math::exp((params.false_northing_m() - northing) / a_ko);
            let chi = core::f64::consts::FRAC_PI_2 - 2.0 * math::atan(t);
            let lat = chi_to_latitude(chi, e);
            // The registry's lon formula works in radians; the kernel's
            // interface is degrees, so the easting term converts and the
            // origin, already in degrees, adds afterward.
            let lon_deg = wrap_degrees(
                ((easting - params.false_easting_m()) / a_ko).to_degrees() + lon_origin,
            );
            Ok([lon_deg, lat.to_degrees(), p[2]])
        }
    }
}

/// The closed-form series recovering geodetic latitude from the
/// conformal latitude chi, coefficients verbatim from the registry's
/// formula text (powers of e^2 through e^8; truncation argument in the
/// module header).
fn chi_to_latitude(chi: f64, e: f64) -> f64 {
    let e2 = e * e;
    let e4 = e2 * e2;
    let e6 = e4 * e2;
    let e8 = e4 * e4;
    chi + (e2 / 2.0 + 5.0 * e4 / 24.0 + e6 / 12.0 + 13.0 * e8 / 360.0) * math::sin(2.0 * chi)
        + (7.0 * e4 / 48.0 + 29.0 * e6 / 240.0 + 811.0 * e8 / 11520.0) * math::sin(4.0 * chi)
        + (7.0 * e6 / 120.0 + 81.0 * e8 / 1120.0) * math::sin(6.0 * chi)
        + (4279.0 * e8 / 161_280.0) * math::sin(8.0 * chi)
}

/// Popular Visualisation Pseudo Mercator, both directions. The reverse
/// is closed-form and exactly inverts the forward, so round trips are
/// machine-tight.
pub(crate) fn apply_web_mercator(
    params: &WebMercatorParams,
    p: [f64; 3],
) -> Result<[f64; 3], KernelRefusal> {
    let radius = params.radius_m();
    let lon_origin = params.longitude_of_origin_deg();
    match params.direction() {
        ProjectionDirection::GeographicToProjected => {
            let (lon_deg, lat_deg) = (p[0], p[1]);
            refuse_at_or_beyond_pole(lat_deg)?;
            let easting =
                params.false_easting_m() + radius * wrap_degrees(lon_deg - lon_origin).to_radians();
            // The note's ln tan(pi/4 + lat/2), evaluated as asinh(tan lat)
            // through the shared isometric-latitude function at e = 0
            // (D63, P8). Identity 1 of the module header (# The psi
            // evaluation form) proves the two equal on |lat| < pi/2, and
            // at e = 0 the function's second term is exactly zero (0 *
            // atanh(0) = 0, and subtracting an exact zero changes no bit),
            // so the result is asinh(tan lat) rounded once. The rewrite is
            // a genuine conditioning improvement near the pole. The
            // literal form rounds pi/4 + lat/2 before taking the tangent,
            // and that rounding is amplified by the tangent's pole, while
            // asinh(tan lat) takes the tangent of the exact input.
            // Measured in the comparison suite. From 45 degrees poleward
            // the evaluation runs through the exact colatitude, with
            // proofs and bounds at `isometric_psi`.
            let psi = isometric_psi(lat_deg, 0.0);
            let northing = params.false_northing_m() + radius * psi;
            Ok([easting, northing, p[2]])
        }
        ProjectionDirection::ProjectedToGeographic => {
            let (easting, northing) = (p[0], p[1]);
            let d = -(northing - params.false_northing_m()) / radius;
            let lat = core::f64::consts::FRAC_PI_2 - 2.0 * math::atan(math::exp(d));
            let lon_deg = wrap_degrees(
                ((easting - params.false_easting_m()) / radius).to_degrees() + lon_origin,
            );
            Ok([lon_deg, lat.to_degrees(), p[2]])
        }
    }
}
