// src/methods/lcc.rs

//! The Lambert Conic Conformal kernel, one kernel for the two standard
//! parallels (EPSG:9802) and one standard parallel (EPSG:9801) layouts,
//! with the typed far-pole, outside-image, and beyond-pole refusals and
//! the explicit apex branches.

// ===========================================================================
// Lambert Conic Conformal, 2SP (EPSG:9802) and 1SP (EPSG:9801).
//
// Formulas verbatim from EPSG Guidance Note 7-2 (IOGP Report 373-07-2,
// July 2026 edition, sections 3.4.1.1 and 3.4.1.2), cross-checked against
// the registry's renderings of methods 9802 "Lambert Conic Conformal
// (2SP)" (parameters 8821, 8822, 8823, 8824, 8826, 8827) and 9801
// "Lambert Conic Conformal (1SP)" (parameters 8801, 8802, 8805, 8806,
// 8807). The note's statement, with t = tan(pi/4 - lat/2) / [(1 - e sin
// lat)/(1 + e sin lat)]^(e/2) and m = cos lat / (1 - e^2 sin^2 lat)^0.5:
//
//   2SP: n  = (ln m1 - ln m2)/(ln t1 - ln t2)
//        F  = m1/(n t1^n),  r = a F t^n  (rF from tF)
//   1SP: n  = sin lat0
//        F  = m0/(n t0^n),  r = a F t^n k0  (r0 from t0)
//   Forward:  theta = n (lon - lon_R)
//             E = E_R + r sin theta
//             N = N_R + r_R - r cos theta
//   Reverse:  r' = +-sqrt[(E - E_R)^2 + (r_R - (N - N_R))^2], sign of n
//             t' = (r'/(a F k))^(1/n)
//             theta' = atan2(E - E_R, r_R - (N - N_R)), both arguments
//                      negated when n is negative
//             lat from t' by the note's iteration; lon = theta'/n + lon_R
//
// # One kernel, two layouts, five constants
//
// Both layouts reduce at construction to the same five kernel constants:
// the cone constant n, a reference radius r_R, the reference isometric
// latitude psi_R, and the grid offsets E_R and N_R (with lambda_R the
// reference longitude). The kernel never branches on the layout. The
// reduction is an identity of the note's own quantities: with ln t = -psi
// (the isometric latitude, proven at the Mercator kernel against the
// note's logarithmic statement; the division by the bracket here flips
// the sign of its term, so ln t = -asinh(tan lat) + e atanh(e sin lat) =
// -psi), the radius of any latitude is
//
//   r(psi) = a F t^n k = (a k m_s / n) exp(-n (psi - psi_s))
//          = r_s exp(-n (psi - psi_s)),
//
// because a F t_s^n k = a k m_s / n = r_s at the defining parallel s
// (parallel 1 for 2SP with k = 1, the natural origin for 1SP with k =
// k0), and t^n / t_s^n = exp(-n (psi - psi_s)). Rebasing to the false
// origin, r(psi) = r_R exp(-n (psi - psi_R)) with r_R = r(psi_F). F
// itself is never formed; it is O(1/n) and needs no separate rounding.
//
// # The sign convention of the southern cone
//
// As the note states, a projection centered in the southern hemisphere
// has negative n and negative r. The constants carry the signs through
// r_s = a k m_s / n, and the reverse applies the note's sign rule by
// negating both atan2 arguments when n is negative (the factor sigma =
// sign of n below), so theta' measures the angle on the cone whichever
// pole the apex points at. The GN 7-2 Vicgrid66 example and the GIGS
// 5103 southern points pin the rule.
//
// # Evaluation forms: the same function, well-conditioned in f64
//
// The literal forms lose accuracy as the cone flattens toward the
// cylinder (small |n|) and, for the 2SP cone constant, as the standard
// parallels close (the measured figures are in the tolerance report).
// The kernel evaluates the note's own functions through algebraically
// identical forms with no cancellation anywhere in the admitted domain
// (P8); each identity is proven at its site, the note's worked-example
// intermediates reproduce (the published worked-example tests), and the
// conditioning gain is measured against a 250-bit evaluation of the
// literal statement (the reference suite). No threshold switches between
// formulas; one form serves every admitted definition.
//
// 1. The cone constant (2SP), at `cone_constant_two_parallels`.
// 2. The forward northing, at `forward`: N - N_R = -r_R expm1(-n dpsi)
//    + 2 r sin^2(theta/2), from r_R - r cos theta = (r_R - r) +
//    r (1 - cos theta), the first term by the r(psi) identity above and
//    the second by the half-angle identity 1 - cos theta =
//    2 sin^2(theta/2). The literal difference subtracts two radii of
//    size about a/|n|, so its rounding grows as 1/|n|; this form's
//    error scales with the grid distance itself.
// 3. The reverse isometric latitude, at `reverse`: with x = E - E_R and
//    y = N - N_R, r'^2 = x^2 + (r_R - y)^2 = r_R^2 (1 + u) where
//    u = (x^2 + y^2)/r_R^2 - 2 y/r_R exactly as real numbers, so
//    ln(r'/r_R) = log1p(u)/2 and psi' = psi_R - log1p(u)/(2n) from
//    -n psi' = ln(r'/(a F k)) = -n psi_R + log1p(u)/2. r' and r_R share
//    n's sign, so the ratio is positive and the half-log applies. The
//    literal ln of a ratio near 1 loses its leading digits; this form
//    loses only the rounding of u.
//
// # The latitude recovery is the Transverse Mercator's proven iteration
//
// The note's iteration for lat from t' is the same fixed point the
// Transverse Mercator reverse runs for Q'': with Q the isometric
// latitude of lat, the note's update is Q <- psi' + e atanh(e tanh Q)
// read through lat = atan(sinh Q). The contraction constant is at most
// e^2 everywhere (the Transverse Mercator header carries the proof), so
// the fixed count QPP_EVALUATIONS (9) proven there lands under one ulp
// at the admitted eccentricity endpoint for every psi', and the
// bit-stillness test re-asserts it for this kernel's whole psi' range.
// The final latitude is atan(sinh(min(|Q''|, 38))) with the sign
// restored: for |Q''| >= 38 the true Gudermannian is within 2 e^-38 of
// pi/2, under half an ulp of pi/2, so the capped argument's rounded
// value equals the correctly rounded result and sinh never overflows.
//
// # Domain: every check reads a quantity computed exactly from the input
//
// Construction refuses the degenerate definitions (equal parallels, the
// cylinder n = 0, a parallel or origin at a pole, the false origin at
// the far pole) on exact f64 comparisons of the stated parameters, and
// the ellipsoid beyond the shared characterized eccentricity edge. Per
// point, the forward refuses a latitude beyond the poles and the far
// pole (the pole the cone opens away from), and computes the apex pole
// explicitly; the reverse takes the apex explicitly and refuses a point
// outside the cone's image. The image check is correctness-forced:
// theta' from atan2 lies in (-pi, pi], but a cone of constant n covers
// only |theta| <= pi |n|, and lon = theta'/n + lon_R for a point outside
// the image names a longitude whose forward lands elsewhere. Reducing
// that longitude onto the circle would return a plausible wrong point
// silently; the refusal says what the input was instead. Coordinates
// near (not at) the far pole grow as exp(|n| |psi|) and stay finite for
// every f64 latitude short of the pole (|psi| stays under 38 there, so
// the exponent stays under about 75); the executor's finiteness check
// stays the backstop, never primary.
// ===========================================================================

use crate::math;
use crate::method::{LambertConicParams, ProjectionDirection};
use crate::methods::KernelRefusal;
use crate::methods::mercator::{isometric_psi, wrap_degrees};
use crate::methods::tm::QPP_EVALUATIONS;

/// The beyond-the-poles refusal (W7). Stated for this method, whose apex
/// pole is in domain while the far pole is not, so neither Mercator's
/// nor the Transverse Mercator's latitude sentence applies.
const BEYOND_POLES_DETAIL: &str = "a value beyond the poles is not a latitude; latitudes must lie between -90 and 90 degrees \
     inclusive";

/// The far-pole refusal (W5): the pole the cone opens away from maps to
/// no finite point.
const FAR_POLE_DETAIL: &str = "the pole beyond the cone's apex is not on the projection";

/// The outside-image refusal (W6). The cone's image spans the angles
/// |theta| <= pi |n| about the central meridian; a point outside it
/// names no longitude.
const OUTSIDE_IMAGE_DETAIL: &str = "the point lies outside the image of the cone (its angle from the central meridian exceeds \
     the cone's span)";

/// Lambert Conic Conformal, both layouts and both directions per the
/// step's declared direction. Points are (lon deg, lat deg) against
/// (easting m, northing m); the third component is never read and
/// returned as given.
pub(crate) fn apply_lambert_conic(
    params: &LambertConicParams,
    p: [f64; 3],
) -> Result<[f64; 3], KernelRefusal> {
    match params.direction() {
        ProjectionDirection::GeographicToProjected => forward(params, p),
        ProjectionDirection::ProjectedToGeographic => reverse(params, p),
    }
}

/// The forward flow: psi through the shared isometric latitude, the
/// radius by the exponential identity, and the northing by the expm1 and
/// half-angle form (module header, identity 2).
// The pole comparisons are exact-value dispatch, intended: the exact far
// pole refuses, the exact apex pole takes the explicit values, and
// anything nearer than 90 computes.
#[allow(clippy::float_cmp)]
fn forward(params: &LambertConicParams, p: [f64; 3]) -> Result<[f64; 3], KernelRefusal> {
    let (lon_deg, lat_deg) = (p[0], p[1]);
    if crate::math::exact::fabs(lat_deg) > 90.0 {
        return Err(KernelRefusal::OutOfDomain {
            detail: BEYOND_POLES_DETAIL,
        });
    }
    let sigma = params.apex_sign();
    // The far pole, refused exactly on the input latitude (W5). The
    // isometric latitude there is infinite on the side the exponential
    // amplifies, so refusing first keeps every computed quantity finite.
    if lat_deg == -sigma * 90.0 {
        return Err(KernelRefusal::OutOfDomain {
            detail: FAR_POLE_DETAIL,
        });
    }
    // The apex pole, computed explicitly: r = 0 there, so the point
    // lands at the apex whatever the longitude. With the reference at
    // the false origin the apex sits r_R above it on the grid; with the
    // reference at the defining parallel (an apex origin) the false
    // origin is the apex itself.
    if lat_deg == sigma * 90.0 {
        let northing = if params.origin_at_apex() {
            params.reference_northing_m()
        } else {
            params.reference_northing_m() + params.reference_radius_m()
        };
        return Ok([params.reference_easting_m(), northing, p[2]]);
    }
    let n = params.cone_constant();
    // psi through the shared isometric-latitude evaluation, colatitude
    // branch included; proofs and bounds at `mercator::isometric_psi`.
    let psi = isometric_psi(lat_deg, params.eccentricity());
    // dpsi is a difference of two isometric latitudes, so its absolute
    // error is a few ulps of the larger magnitude; the radius identity
    // (module header) turns it into the radius with one exp rounding.
    let dpsi = psi - params.reference_psi();
    let r = params.reference_radius_m() * math::exp(-n * dpsi);
    let theta = n * wrap_degrees(lon_deg - params.reference_longitude_deg()).to_radians();
    let easting = params.reference_easting_m() + r * math::sin(theta);
    let northing = if params.origin_at_apex() {
        // The reference radius is the defining parallel's, and the
        // false origin is the apex (r_R = 0 in the note's terms), so
        // the literal northing has no cancellation to remove.
        params.reference_northing_m() - r * math::cos(theta)
    } else {
        // N - N_R = (r_R - r) + r (1 - cos theta)
        //         = -r_R expm1(-n dpsi) + 2 r sin^2(theta / 2),
        // identity 2 of the module header: the first term by r =
        // r_R exp(-n dpsi), the second by the half-angle identity.
        let half = math::sin(theta / 2.0);
        params.reference_northing_m() - params.reference_radius_m() * math::expm1(-n * dpsi)
            + 2.0 * r * half * half
    };
    Ok([easting, northing, p[2]])
}

/// The reverse flow: psi' by the log1p identity (module header,
/// identity 3), theta' by the note's sign rule, the latitude by the
/// Transverse Mercator's proven fixed-count iteration, and the explicit
/// apex branch.
// The apex comparisons are exact-value dispatch, intended: an exactly
// zero radius takes the documented longitude convention. The
// single-character names are the note's own symbols (n, x, y, u), kept
// so the code reads against the formulas, as in the geocentric kernel.
#[allow(clippy::float_cmp, clippy::many_single_char_names)]
fn reverse(params: &LambertConicParams, p: [f64; 3]) -> Result<[f64; 3], KernelRefusal> {
    let (easting, northing) = (p[0], p[1]);
    let n = params.cone_constant();
    let sigma = params.apex_sign();
    let x = easting - params.reference_easting_m();
    let y = northing - params.reference_northing_m();
    let (psi_prime, theta_prime) = if params.origin_at_apex() {
        // The reference radius is the defining parallel's and the apex
        // is the false origin itself, so the radius is the plain
        // distance from it, with n's sign (the note's rule).
        let r_prime = math::hypot(x, y);
        if r_prime == 0.0 {
            // The apex, exactly. Every meridian meets it; the
            // documented convention returns the reference longitude.
            return Ok([params.reference_longitude_deg(), sigma * 90.0, p[2]]);
        }
        // psi' = psi_s - ln(r'/r_s)/n, the r(psi) identity read
        // backward at the defining parallel; the signed radii cancel
        // their shared sign in the ratio, so the logarithm's argument
        // is positive.
        let psi_prime =
            params.reference_psi() - math::ln(r_prime / (sigma * params.reference_radius_m())) / n;
        // theta' = atan2(sigma x, sigma (r_R - y)) with r_R = 0.
        (psi_prime, math::atan2(sigma * x, sigma * -y))
    } else {
        // u = r'^2/r_R^2 - 1, computed from the input without forming
        // r' (identity 3 of the module header).
        let r_ref = params.reference_radius_m();
        let u = (x * x + y * y) / (r_ref * r_ref) - 2.0 * y / r_ref;
        if u <= -1.0 {
            // The apex, within rounding: r'^2 <= 0 can only mean the
            // true radius vanished below the rounding of u. Exactly on
            // the apex (both components of r' zero) the longitude is
            // the documented convention; within rounding of it, theta'
            // still names the meridian the input sits on.
            let lon_deg = if x == 0.0 && r_ref - y == 0.0 {
                params.reference_longitude_deg()
            } else {
                let theta_prime = math::atan2(sigma * x, sigma * (r_ref - y));
                wrap_degrees((theta_prime / n).to_degrees() + params.reference_longitude_deg())
            };
            return Ok([lon_deg, sigma * 90.0, p[2]]);
        }
        let psi_prime = params.reference_psi() - math::log1p(u) / (2.0 * n);
        (psi_prime, math::atan2(sigma * x, sigma * (r_ref - y)))
    };
    // The image check (W6), on theta' straight from the input: the cone
    // covers |theta| <= pi |n| about the central meridian. A point
    // within ulps of the boundary ray may refuse, loudly, as the
    // Transverse Mercator's 90-degree meridian does.
    if crate::math::exact::fabs(theta_prime) > core::f64::consts::PI * crate::math::exact::fabs(n) {
        return Err(KernelRefusal::OutOfDomain {
            detail: OUTSIDE_IMAGE_DETAIL,
        });
    }
    // The note's iteration for the latitude, run as the Transverse
    // Mercator's proven fixed point on the isometric latitude: Q'' <-
    // psi' + e atanh(e tanh Q''), seeded with psi', exactly
    // QPP_EVALUATIONS evaluations (the count's proof is in the
    // Transverse Mercator header; the contraction constant e^2 holds
    // for every Q, so the count holds for this kernel's whole psi'
    // range, re-asserted by the bit-stillness test).
    let e = params.eccentricity();
    let mut qpp = psi_prime + e * math::atanh(e * math::tanh(psi_prime));
    for _ in 1..QPP_EVALUATIONS {
        qpp = psi_prime + e * math::atanh(e * math::tanh(qpp));
    }
    // The capped Gudermannian (module header): for |Q''| >= 38 the true
    // latitude is within half an ulp of the pole, so the capped
    // argument's rounded value equals the correctly rounded result and
    // sinh never overflows.
    let capped = crate::math::exact::fmin(crate::math::exact::fabs(qpp), 38.0);
    let lat_deg = crate::math::exact::copysign(math::atan(math::sinh(capped)).to_degrees(), qpp);
    let lon_deg = wrap_degrees((theta_prime / n).to_degrees() + params.reference_longitude_deg());
    Ok([lon_deg, lat_deg, p[2]])
}

// ===========================================================================
// Construction arithmetic: the cone constant and the parallel radius
// ===========================================================================

/// The 2SP cone constant n = ln(m1/m2) / (psi2 - psi1), evaluated in the
/// cancellation-free forms, one form for every pair of parallels.
///
/// # The identities, step by step
///
/// Write c, s for the cosine and sine of a parallel, and let delta =
/// (lat2 - lat1)/2 and mean = lat1 + delta in degrees, so that lat2 =
/// mean + delta and lat1 = mean - delta as real numbers.
///
/// 1. `delta` is exact when the parallels lie within a factor of two of
///    each other, by Sterbenz's lemma applied to the subtraction, and
///    otherwise one correctly rounded subtraction and halving (the
///    halving is exact); `mean` adds one rounding.
/// 2. `D_s` = sin lat2 - sin lat1 = 2 cos(mean) sin(delta), the product
///    form of the sine difference, exact as a statement about real
///    numbers; evaluated as the product, its relative error is a few
///    ulps whatever the separation, where the literal subtraction of
///    two sines cancels.
/// 3. c1/c2 - 1 = (c1 - c2)/c2 = 2 sin(mean) sin(delta) / c2 = A, the
///    product form of the cosine difference, so ln(c1/c2) = log1p(A)
///    with only A's rounding.
/// 4. (1 - e^2 s1^2)/(1 - e^2 s2^2) - 1 = e^2 (s2^2 - s1^2) /
///    (1 - e^2 s2^2) = e^2 `D_s` (s1 + s2) / (1 - e^2 s2^2) = B, by the
///    difference of squares, so the m-ratio's logarithm is ln(m1/m2) =
///    log1p(A) - log1p(B)/2.
/// 5. psi2 - psi1 is the asinh difference minus e times the atanh
///    difference. The asinh difference: asinh a - asinh b =
///    asinh(a sqrt(1 + b^2) - b sqrt(1 + a^2)) (from the addition law
///    for sinh), and with a = tan lat2, b = tan lat1, and
///    sqrt(1 + tan^2) = sec on |lat| < 90 the argument is (s2 - s1) /
///    (c1 c2) = `D_s`/(c1 c2). The atanh difference: atanh u - atanh v =
///    atanh((u - v)/(1 - u v)) on |u|, |v| < 1, with u = e s2, v =
///    e s1, giving e atanh(e `D_s` / (1 - e^2 s1 s2)).
///
/// Every factor is computed once from the parallels; no subtraction of
/// nearly equal quantities remains, so the relative error of n stays at
/// a few ulps however close the parallels are (measured against the
/// 250-bit reference in the stress suite).
pub(crate) fn cone_constant_two_parallels(
    first_parallel_deg: f64,
    second_parallel_deg: f64,
    eccentricity: f64,
) -> f64 {
    let e = eccentricity;
    let delta = ((second_parallel_deg - first_parallel_deg) / 2.0).to_radians();
    let mean = (first_parallel_deg + (second_parallel_deg - first_parallel_deg) / 2.0).to_radians();
    let lat1 = first_parallel_deg.to_radians();
    let lat2 = second_parallel_deg.to_radians();
    let (s1, c1) = math::sin_cos(lat1);
    let (s2, c2) = math::sin_cos(lat2);
    let sine_difference = 2.0 * math::cos(mean) * math::sin(delta);
    let a = 2.0 * math::sin(mean) * math::sin(delta) / c2;
    let b = e * e * sine_difference * (s1 + s2) / (1.0 - e * e * s2 * s2);
    let ln_m_ratio = math::log1p(a) - 0.5 * math::log1p(b);
    let psi_difference = math::asinh(sine_difference / (c1 * c2))
        - e * math::atanh(e * sine_difference / (1.0 - e * e * s1 * s2));
    ln_m_ratio / psi_difference
}

/// The radius of the defining parallel, `r_s` = a k `m_s` / n with m =
/// cos lat / sqrt(1 - e^2 sin^2 lat), the note's m evaluated literally
/// (no cancellation: every factor is a single value of its latitude).
pub(crate) fn parallel_radius_m(
    semi_major_m: f64,
    scale: f64,
    parallel_deg: f64,
    eccentricity: f64,
    cone_constant: f64,
) -> f64 {
    let lat = parallel_deg.to_radians();
    let (s, c) = math::sin_cos(lat);
    let e = eccentricity;
    let m = c / crate::math::exact::sqrt(1.0 - e * e * s * s);
    semi_major_m * scale * m / cone_constant
}

// ===========================================================================
// In-crate intermediates test
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::{cone_constant_two_parallels, parallel_radius_m};

    /// The US survey foot in meters, the exact defining ratio.
    const FTUS_M: f64 = 1200.0 / 3937.0;

    fn dms(degrees: f64, minutes: f64) -> f64 {
        crate::math::exact::copysign(crate::math::exact::fabs(degrees) + minutes / 60.0, degrees)
    }

    fn eccentricity_from_semi_minor(a: f64, b: f64) -> f64 {
        crate::math::exact::sqrt(1.0 - (b / a) * (b / a))
    }

    /// The three GN 7-2 worked examples' printed constants, reproduced
    /// by the construction arithmetic: Texas n 0.48991263 and rF
    /// 37807441.20 ftUS; Vicgrid66 n -0.6018461050 and rF
    /// -8472661.3202 (the exact 250-bit recomputation of the note's
    /// own flow; the note prints -8472661.322, 1.8 mm away, one of the
    /// four printed intermediates its exact flow contradicts); Jamaica
    /// n sin 18 degrees and rO 19636447.86.
    #[test]
    fn lambert_constants_reproduce_the_worked_examples() {
        // Texas (2SP, Clarke 1866 by a and b, grid in US survey feet).
        let e = eccentricity_from_semi_minor(6_378_206.4, 6_356_583.8);
        let n = cone_constant_two_parallels(dms(28.0, 23.0), dms(30.0, 17.0), e);
        assert!(
            crate::math::exact::fabs(n - 0.489_912_63) <= 5.0e-9,
            "Texas n {n}"
        );
        let r1 = parallel_radius_m(6_378_206.4, 1.0, dms(28.0, 23.0), e, n);
        let psi1 = crate::methods::mercator::isometric_psi(dms(28.0, 23.0), e);
        let psi_f = crate::methods::mercator::isometric_psi(dms(27.0, 50.0), e);
        let r_f = r1 * crate::math::exp(-n * (psi_f - psi1));
        assert!(
            crate::math::exact::fabs(r_f / FTUS_M - 37_807_441.20) <= 1.0e-2,
            "Texas rF {} ftUS",
            r_f / FTUS_M
        );
        // Vicgrid66 (2SP, southern): the signs carry through.
        let f = 1.0 / 298.25;
        let e = crate::math::exact::sqrt(f * (2.0 - f));
        let n = cone_constant_two_parallels(-36.0, -38.0, e);
        // The note prints -0.6018461050 where the exact flow gives
        // -0.60184610507: the last printed digit is truncated, not
        // rounded, so the window is a full final digit.
        assert!(
            crate::math::exact::fabs(n - -0.601_846_105_0) <= 1.0e-10,
            "Vicgrid n {n}"
        );
        let r1 = parallel_radius_m(6_378_160.0, 1.0, -36.0, e, n);
        let psi1 = crate::methods::mercator::isometric_psi(-36.0, e);
        let psi_f = crate::methods::mercator::isometric_psi(-37.0, e);
        let r_f = r1 * crate::math::exp(-n * (psi_f - psi1));
        assert!(
            crate::math::exact::fabs(r_f - -8_472_661.320_2) <= 1.0e-3,
            "Vicgrid rF {r_f}"
        );
        // Jamaica (1SP): n is the sine of the origin latitude by the
        // note's own statement, and rO carries the unit scale.
        let e = eccentricity_from_semi_minor(6_378_206.4, 6_356_583.8);
        let n = crate::math::sin(18.0_f64.to_radians());
        assert!(
            crate::math::exact::fabs(n - 0.309_016_99) <= 5.0e-9,
            "Jamaica n {n}"
        );
        let r_o = parallel_radius_m(6_378_206.4, 1.0, 18.0, e, n);
        assert!(
            crate::math::exact::fabs(r_o - 19_636_447.86) <= 1.0e-2,
            "Jamaica rO {r_o}"
        );
    }
}
