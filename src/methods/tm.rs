// src/methods/tm.rs

//! The Transverse Mercator kernel, the JHS (Krueger, fourth order in n)
//! formulas of EPSG method 9807, with the typed band refusal, the
//! far-hemisphere refusals, and the fixed-count reverse iteration.

// ===========================================================================
// Transverse Mercator (EPSG:9807), computed with the JHS formulas.
//
// Formulas and coefficients verbatim from EPSG Guidance Note 7-2 (IOGP
// Report 373-07-2, July 2026 edition, section 3.5.3.1, "JHS formulas"),
// cross-checked against the registry's rendering of method 9807
// "Transverse Mercator" with parameters "Latitude of natural origin"
// (8801, degree), "Longitude of natural origin" (8802, degree), "Scale
// factor at natural origin" (8805, unity), "False easting" (8806,
// "metre"), and "False northing" (8807, "metre").
//
// Constants of the projection, with n the third flattening f / (2 - f):
//   B  = [a / (1 + n)] (1 + n^2/4 + n^4/64)
//   h1 = n/2 - (2/3)n^2 + (5/16)n^3 + (41/180)n^4
//   h2 = (13/48)n^2 - (3/5)n^3 + (557/1440)n^4
//   h3 = (61/240)n^3 - (103/140)n^4
//   h4 = (49561/161280)n^4
// and for the reverse:
//   h1' = n/2 - (2/3)n^2 + (37/96)n^3 - (1/360)n^4
//   h2' = (1/48)n^2 + (1/15)n^3 - (437/1440)n^4
//   h3' = (17/480)n^3 - (37/840)n^4
//   h4' = (4397/161280)n^4
// The meridional arc to the origin, MO, and the forward and reverse
// point flows are as the note states them; both are reproduced beside
// the code below. The series is Krueger's, fourth order in n; the note
// publishes it from the Finnish JHS 154 specification, which is why the
// engine and its records call this statement of 9807 "the JHS formulas".
//
// # The characterized range is a band about the central meridian
//
// The truncation of the fourth-order series grows with the transverse
// conformal coordinate eta, the quantity the series' hyperbolic terms amplify,
// and only weakly with position along the meridian. The engine characterizes
// the band |eta| <= 0.6 and refuses points beyond it with a typed range
// refusal carrying the distance in meters (B eta). The bound was derived by a
// 2D sweep over (xi, eta) of this kernel against an exact transverse Mercator
// reference (Thompson and Lee's equations per Karney 2011, reimplemented
// test-side and anchored to Karney's published 287,000-point test set). At the
// largest admitted third flattening (n = 0.0036261556571489315, the e = 0.12
// endpoint), the measured worst truncation inside the band is 0.516 mm and the
// worst JHS round trip is 0.505 mm on an Earth-sized ellipsoid, both under the
// crate's sub-millimeter standard, while eta = 0.7 measures over a millimeter
// (asserted by the tests). This makes 0.6 the largest one-decimal bound that
// meets the standard. On WGS 84 the same band measures 11 um. The guidance
// note's own "wide band" discussion contemplates about 40 degrees of
// longitude. The engine's band is what the arbiter-grade reference
// demonstrates, about 3,813 km on an Earth-sized ellipsoid, reaching 4 degrees
// from the origin on the equator with an 8.6x margin in eta. The sweep figures
// are version-stamped in the tolerance report.
//
// # Every range check reads a quantity computed exactly from the input
//
// The forward check reads eta0 = atanh(cos beta sin dlon), closed-form
// in the input latitude and longitude; the reverse check reads the
// input easting against B k0 directly. No check reads series output, so
// a truncation-corrupted value can never vouch for itself.
//
// # The far hemisphere is refused, not aliased
//
// Since sin(180 - x) = sin x, the forward formulas map a longitude more
// than 90 degrees from the origin onto its near-hemisphere image, and
// at high latitude the eta band does not catch it. The forward
// direction refuses |dlon| > 90 after reduction onto the circle;
// exactly 90 stays in domain off the equator, where its eta is finite.
// On the equator 90 degrees out the projection itself is singular, at
// infinite distance. That is an out-of-domain fact, like Mercator's
// pole, and the forward refuses it as such, detected exactly on the
// input where the conformal argument cos beta sin dlon reaches 1,
// before any infinite quantity is formed. Every refusal field on every
// path is therefore finite. The approach to the point refuses with the
// band's range error and a finite distance. The reverse direction
// refuses |xi'| > pi/2, the image of the pole, a line no series term
// crosses.
//
// # The poles are in domain and computed
//
// The projection maps each pole to a finite point on the central
// meridian. At |lat| = 90 the conformal latitude is beta = +-pi/2
// exactly and eta0 = 0, as the note states for MO at the pole. The
// series terms then carry sin(2 xi0) = sin(+-pi), which is zero to
// rounding, and the northing lands on the pole's arc.
// The reverse at the pole's image recovers the pole to rounding, and
// where cos beta' is exactly zero the longitude is the longitude of
// origin. This is a documented convention. Every meridian meets the
// pole, and the origin's is the one the grid is built on.
//
// # Evaluation forms: the same function, well-conditioned in f64
//
// The note's statement writes three recoveries through asin, and one
// through tan of a recovered angle, as xi0 = asin(sin beta cosh eta0),
// beta' = asin(sin xi0' / cosh eta0') followed by Q' = asinh(tan beta'),
// and lambda = lambda0 + asin(tanh eta0' / cos beta'). Evaluated
// literally in f64, the asin arguments reach 1 exactly on the image of
// the |dlon| = 90 curve and at its endpoint, the pole, where asin's
// derivative is singular. Ordinary rounding of the arguments is then
// amplified to square-root-of-ulp scale, measured against the anchored
// exact reference at up to 0.127 m in two slivers. The definition is the
// mathematical statement, and the evaluation form is implementation
// (P8). This kernel evaluates the same function through algebraically
// identical forms with no singular derivative anywhere in the admitted
// domain, each identity proven here, the worked example's printed
// intermediates reproduced by the forms (the worked-example test), and the conditioning gain
// measured against the anchored reference (the characterization sweep
// covers the former slivers). Computing a different function is never
// permitted, and these forms compute the note's.
//
// 1. beta is never formed as an angle. From beta = atan(sinh Q):
//    sin(atan x) = x / sqrt(1 + x^2) and cos(atan x) = 1 / sqrt(1 + x^2)
//    with x = sinh Q give sin beta = sinh Q / cosh Q = tanh Q and
//    cos beta = 1 / cosh Q, exactly.
// 2. Forward, xi0 = atan2(sin beta, cos beta cos dlon). From
//    eta0 = atanh(cos beta sin dlon) and cosh(atanh x) = 1 / sqrt(1 - x^2):
//    sin xi0 = sin beta cosh eta0 = sin beta / sqrt(1 - cos^2 beta sin^2 dlon);
//    cos xi0 = +sqrt(1 - sin^2 xi0)
//            = sqrt(1 - cos^2 beta sin^2 dlon - sin^2 beta) / sqrt(...)
//            = sqrt(cos^2 beta (1 - sin^2 dlon)) / sqrt(...)
//            = cos beta cos dlon / sqrt(...),
//    the last step because |dlon| <= 90 makes cos dlon >= 0 and
//    xi0 in [-pi/2, pi/2] makes the root's sign positive. The common
//    positive denominator cancels in atan2. Its two arguments vanish
//    together only at sin beta = 0 and cos dlon = 0, the equatorial
//    singular point, which is refused before xi0 is formed.
// 3. Reverse, Q' without tan near 90 degrees. From the note's
//    sin beta' = sin xi0' / cosh eta0' and cosh^2 = 1 + sinh^2:
//    cos beta' = sqrt(cosh^2 eta0' - sin^2 xi0') / cosh eta0'
//              = sqrt(sinh^2 eta0' + cos^2 xi0') / cosh eta0',
//    so tan beta' = sin xi0' / sqrt(sinh^2 eta0' + cos^2 xi0') and
//    Q' = asinh(tan beta') evaluates asinh of that ratio; tan of a
//    recovered angle never occurs. The root is hypot, which cannot
//    overflow or lose the small component.
// 4. Reverse, dlon = atan2(sinh eta0', cos xi0'). The conformal pair
//    (xi0', eta0') is the image of (beta', dlon) under the forward
//    relations, so sinh eta0' = cos beta' sin dlon cosh eta0' and
//    cos xi0' = cos beta' cos dlon cosh eta0' (identity 2 read
//    backward); their ratio is tan dlon and the common positive factor
//    cancels in atan2. Both arguments vanish together only where
//    cos beta' = 0: the pole's image, taken by the explicit branch
//    below, which returns the longitude of origin by the documented
//    convention rather than relying on what atan2(0, 0) returns.
// No asin, no acos, and no tan of a computed angle remains in either
// direction; the audit of every remaining inverse or unbounded function
// is summarized on each site below.
//
// # The fixed-count iteration, proven in advance
//
// The reverse recovers Q'' from Q' by the note's iteration Q'' <- Q' +
// e atanh(e tanh Q''). The update's derivative in Q'' is e^2
// sech^2(Q'') / (1 - e^2 tanh^2(Q'')), which is largest at Q'' = 0
// where it equals e^2. The map is therefore a contraction with constant
// at most e^2 everywhere, and the fixed point is unique. The starting
// error of Q'' = Q' + e atanh(e tanh Q') is at most e atanh(e), the
// full size of the correction term. At the admitted eccentricity
// endpoint e = 0.12 the a priori error after the first evaluation plus
// k further sweeps is bounded by e atanh(e) (e^2)^k = 0.01447
// (0.0144)^k, which falls below 2.7e-17, under one ulp of a Q'' of
// order 1, at k = 8. The kernel runs the first evaluation plus 8
// refinements, 9 evaluations in all, the same count for every point and
// every admitted ellipsoid. No convergence test exists, so no
// convergence failure can, since iterating a contraction past its fixed
// point's rounding neighborhood leaves the iterate fixed. The tests
// assert at the endpoint that a continued iteration changes nothing.
// ===========================================================================

use crate::math;
use crate::method::{ProjectionDirection, TransverseMercatorParams};
use crate::methods::KernelRefusal;
use crate::methods::mercator::wrap_degrees;

/// The characterized band in the transverse conformal coordinate eta.
/// The module header carries the sweep that measured it. The literal is
/// the f64 nearest 0.6; the band is everything at or under it, and the
/// next representable value refuses.
pub(crate) const TM_CHARACTERIZED_ETA: f64 = 0.6;

/// Evaluations of the reverse iteration's update, first application
/// included. The module header carries the contraction proof that this
/// count lands under one ulp at the admitted eccentricity endpoint.
pub(crate) const QPP_EVALUATIONS: u32 = 9;

/// The refusal detail for a value beyond the poles. The poles
/// themselves are in domain, since this method maps them to finite
/// points.
const LATITUDE_DETAIL: &str = "latitudes must lie between -90 and 90 degrees inclusive; the poles themselves are in \
     domain and project to finite points";

/// The forward far-hemisphere refusal. Beyond 90 degrees from the
/// origin the formulas alias onto the near hemisphere.
const FAR_HEMISPHERE_FORWARD_DETAIL: &str = "longitudes must lie within 90 degrees of the longitude of origin; farther points alias \
     onto the near hemisphere under these formulas";

/// The reverse far-hemisphere refusal, beyond the pole's image on the
/// rectified arc.
const FAR_HEMISPHERE_INVERSE_DETAIL: &str = "the rectified arc coordinate must lie within a quarter circle of the equator; farther \
     northings lie beyond the pole's image and alias under these formulas";

/// The singular point's refusal. Where the conformal argument reaches 1
/// exactly, the projection itself is singular, an out-of-domain fact
/// like Mercator's pole, not a characterization gap. Refusing it here
/// keeps every error field finite.
const SINGULAR_POINT_DETAIL: &str = "the equator 90 degrees from the longitude of origin is the method's singular point, at \
     infinite distance from the central meridian";

/// The reverse refusal for an easting whose scale-removed distance
/// overflows f64: the range refusal would have to report an infinite
/// value, and no refusal field carries infinity, so the point is
/// refused as what it is, immeasurably far outside the domain.
const IMMEASURABLE_EASTING_DETAIL: &str = "the easting's distance from the central meridian overflows double precision once the \
     scale is removed; the point lies immeasurably beyond the characterized band";

/// Transverse Mercator, both directions per the step's declared
/// direction. Points are (lon deg, lat deg) against (easting m,
/// northing m); the third component is never read and returned as given.
pub(crate) fn apply_transverse_mercator(
    params: &TransverseMercatorParams,
    p: [f64; 3],
) -> Result<[f64; 3], KernelRefusal> {
    match params.direction() {
        ProjectionDirection::GeographicToProjected => forward(params, p),
        ProjectionDirection::ProjectedToGeographic => reverse(params, p),
    }
}

/// The forward flow, exactly as the note states it, through Q, beta, eta0, xi0,
/// the four series terms each way, then E and N.
// The pole comparison is an exact-value dispatch, intended: 90 exactly
// takes the explicit pole values, anything nearer than 90 computes.
#[allow(clippy::float_cmp)]
fn forward(params: &TransverseMercatorParams, p: [f64; 3]) -> Result<[f64; 3], KernelRefusal> {
    let (lon_deg, lat_deg) = (p[0], p[1]);
    if crate::math::exact::fabs(lat_deg) > 90.0 {
        return Err(KernelRefusal::OutOfDomain {
            detail: LATITUDE_DETAIL,
        });
    }
    let dlon_deg = wrap_degrees(lon_deg - params.longitude_of_origin_deg());
    // The hemisphere check does not apply at the poles, where longitude
    // is degenerate. Every longitude names the same point, the formulas
    // place it on the central meridian (eta0 = 0), and nothing aliases.
    if crate::math::exact::fabs(dlon_deg) > 90.0 && crate::math::exact::fabs(lat_deg) != 90.0 {
        return Err(KernelRefusal::OutOfDomain {
            detail: FAR_HEMISPHERE_FORWARD_DETAIL,
        });
    }
    let e = params.eccentricity();
    // The conformal latitude through its tangent forms, with sin beta =
    // tanh Q and cos beta = 1 / cosh Q (module header, identity 1), so
    // beta is never formed as an angle. The exact pole keeps the
    // explicit special case, sin beta = +-1 and cos beta = 0 exactly,
    // mirroring the note's statement of the pole. The computed
    // route lands within an ulp of these but not on them (tanh of the
    // rounded pole's Q is 1.0 while 1 / cosh is 1.5e-17, not 0). Audit:
    // tan runs on |lat| < 90 strictly, asinh is well-conditioned on the
    // whole line, and atanh(e sin lat) has its argument bounded by e <=
    // 0.12.
    let (sin_beta, cos_beta) = if crate::math::exact::fabs(lat_deg) == 90.0 {
        (crate::math::exact::copysign(1.0, lat_deg), 0.0)
    } else {
        let lat = lat_deg.to_radians();
        let q = super::isometric_from_trig(math::tan(lat), math::sin(lat), e);
        (math::tanh(q), 1.0 / math::cosh(q))
    };
    let dlon = dlon_deg.to_radians();
    // The singular point, detected exactly on the input quantity. The
    // conformal argument cos beta sin dlon reaches 1 only where the
    // projection itself is singular (the equator 90 degrees out, where
    // cos beta = 1 exactly and sin dlon rounds to 1), and the product
    // of two values at most 1 cannot round above 1, so the comparison
    // is equality at the edge. Refusing here keeps eta0 finite on every
    // later path, and no refusal field ever carries infinity.
    let conformal_argument = cos_beta * math::sin(dlon);
    if crate::math::exact::fabs(conformal_argument) >= 1.0 {
        return Err(KernelRefusal::OutOfDomain {
            detail: SINGULAR_POINT_DETAIL,
        });
    }
    // Audit: atanh's argument is bounded by tanh(0.6) = 0.537 for every
    // admitted point (the band check below bounds the result) and is
    // strictly under 1 for every refused one (the singular point is
    // already gone), so eta0 is finite wherever it is formed. A refused
    // point's eta0 feeds only the refusal's value field, which is
    // therefore finite too. At the exact pole it is atanh(0) = 0.
    let eta0 = math::atanh(conformal_argument);
    // The band check, on the closed-form eta0, before any series term.
    if crate::math::exact::fabs(eta0) > TM_CHARACTERIZED_ETA {
        return Err(KernelRefusal::OutsideCharacterizedRange {
            method: "EPSG:9807",
            quantity: "distance from central meridian",
            value: params.rectifying_radius_m() * crate::math::exact::fabs(eta0),
            maximum: params.rectifying_radius_m() * TM_CHARACTERIZED_ETA,
        });
    }
    // Identity 2 (module header). The arguments vanish together only at
    // the equatorial singular point, refused just above. At the pole,
    // atan2(+-1, +-0) is exactly +-pi/2.
    let xi0 = math::atan2(sin_beta, cos_beta * math::cos(dlon));
    let [h1, h2, h3, h4] = params.forward_coefficients();
    let xi = xi0
        + h1 * math::sin(2.0 * xi0) * math::cosh(2.0 * eta0)
        + h2 * math::sin(4.0 * xi0) * math::cosh(4.0 * eta0)
        + h3 * math::sin(6.0 * xi0) * math::cosh(6.0 * eta0)
        + h4 * math::sin(8.0 * xi0) * math::cosh(8.0 * eta0);
    let eta = eta0
        + h1 * math::cos(2.0 * xi0) * math::sinh(2.0 * eta0)
        + h2 * math::cos(4.0 * xi0) * math::sinh(4.0 * eta0)
        + h3 * math::cos(6.0 * xi0) * math::sinh(6.0 * eta0)
        + h4 * math::cos(8.0 * xi0) * math::sinh(8.0 * eta0);
    let b = params.rectifying_radius_m();
    let ko = params.scale_factor();
    let easting = params.false_easting_m() + ko * b * eta;
    let northing = params.false_northing_m() + ko * (b * xi - params.origin_arc_m());
    Ok([easting, northing, p[2]])
}

/// The reverse flow, exactly as the note states it. It forms eta' and
/// xi' from the input, the four primed series terms each way, beta',
/// then Q'' by the fixed-count iteration, then latitude and longitude.
fn reverse(params: &TransverseMercatorParams, p: [f64; 3]) -> Result<[f64; 3], KernelRefusal> {
    let (easting, northing) = (p[0], p[1]);
    let e = params.eccentricity();
    let b = params.rectifying_radius_m();
    let ko = params.scale_factor();
    let etap = (easting - params.false_easting_m()) / (b * ko);
    let xip = ((northing - params.false_northing_m()) + ko * params.origin_arc_m()) / (b * ko);
    if crate::math::exact::fabs(xip) > core::f64::consts::FRAC_PI_2 {
        return Err(KernelRefusal::OutOfDomain {
            detail: FAR_HEMISPHERE_INVERSE_DETAIL,
        });
    }
    if crate::math::exact::fabs(etap) > TM_CHARACTERIZED_ETA {
        // The reported distance is the input easting with the scale
        // removed. For a finite easting within about 0.04 percent of
        // the f64 maximum, that division overflows. The true distance
        // exists but cannot be stated in double precision, and a
        // refusal field never carries infinity, so such a point is
        // refused as out of domain instead.
        let value = crate::math::exact::fabs(easting - params.false_easting_m()) / ko;
        if !value.is_finite() {
            return Err(KernelRefusal::OutOfDomain {
                detail: IMMEASURABLE_EASTING_DETAIL,
            });
        }
        return Err(KernelRefusal::OutsideCharacterizedRange {
            method: "EPSG:9807",
            quantity: "distance from central meridian",
            value,
            maximum: b * TM_CHARACTERIZED_ETA,
        });
    }
    let [h1p, h2p, h3p, h4p] = params.reverse_coefficients();
    // The note's xi0' and eta0': the conformal coordinates recovered by
    // subtracting the four primed series terms.
    let xi_conformal = xip
        - (h1p * math::sin(2.0 * xip) * math::cosh(2.0 * etap)
            + h2p * math::sin(4.0 * xip) * math::cosh(4.0 * etap)
            + h3p * math::sin(6.0 * xip) * math::cosh(6.0 * etap)
            + h4p * math::sin(8.0 * xip) * math::cosh(8.0 * etap));
    let eta_conformal = etap
        - (h1p * math::cos(2.0 * xip) * math::sinh(2.0 * etap)
            + h2p * math::cos(4.0 * xip) * math::sinh(4.0 * etap)
            + h3p * math::cos(6.0 * xip) * math::sinh(6.0 * etap)
            + h4p * math::cos(8.0 * xip) * math::sinh(8.0 * etap));
    // The recoveries through identities 3 and 4 (module header), so
    // beta' is never formed as an angle and tan of a computed angle
    // never occurs. Audit: the series arguments are bounded (|8 eta'|
    // <= 4.8 in the band), hypot vanishes only at the pole's image,
    // taken by the explicit branch, asinh is well-conditioned on the
    // whole line, atanh(e tanh Q'') has its argument bounded by e <=
    // 0.12, and atan of sinh is well-conditioned.
    let sin_xi0 = math::sin(xi_conformal);
    let cos_xi0 = math::cos(xi_conformal);
    let sinh_eta0 = math::sinh(eta_conformal);
    let denominator = math::hypot(sinh_eta0, cos_xi0);
    if denominator == 0.0 {
        // The pole's image. Every meridian meets the pole, and the
        // documented convention returns the longitude of origin; the
        // latitude is the pole sin xi0' points at. This is stated
        // explicitly, never left to what atan2(0, 0) happens to return.
        return Ok([
            params.longitude_of_origin_deg(),
            crate::math::exact::copysign(90.0, sin_xi0),
            p[2],
        ]);
    }
    // Q' = asinh(tan beta') through identity 3.
    let qp = math::asinh(sin_xi0 / denominator);
    // The fixed-count iteration (module header has the proof). The
    // first evaluation seeds with Q', the note's own starting point.
    let mut qpp = qp + e * math::atanh(e * math::tanh(qp));
    for _ in 1..QPP_EVALUATIONS {
        qpp = qp + e * math::atanh(e * math::tanh(qpp));
    }
    let lat_deg = math::atan(math::sinh(qpp)).to_degrees();
    // dlon through identity 4; the arguments vanish together only at
    // the pole's image, already returned above.
    let dlon_deg = math::atan2(sinh_eta0, cos_xi0).to_degrees();
    let lon_deg = wrap_degrees(dlon_deg + params.longitude_of_origin_deg());
    Ok([lon_deg, lat_deg, p[2]])
}
