// src/methods/geocentric.rs

//! The geographic/geocentric conversion kernel, with EPSG:9602 forward, the
//! Vermeille (2011) closed-form inverse, and the typed refusal on the
//! singular disc where geodetic latitude is not single-valued.

// ===========================================================================
// Geographic/geocentric conversions (EPSG:9602).
//
// Forward (geographic to geocentric) is the standard closed form from
// EPSG Guidance Note 7-2:
//
//   nu = a / sqrt(1 - e^2 sin^2(phi))
//   X = (nu + h) cos(phi) cos(lambda)
//   Y = (nu + h) cos(phi) sin(lambda)
//   Z = (nu (1 - e^2) + h) sin(phi)
//
// The inverse is the closed-form analytical solution of Vermeille (2011),
// "An analytical method to transform geocentric into geodetic
// coordinates", Journal of Geodesy 85(2):105-117,
// doi:10.1007/s00190-010-0419-x. Nothing iterates. The operation sequence
// is fixed, so results are identical on every platform, and no
// convergence failure can exist here.
//
// # The inverse, by branch
//
// With p = (X^2 + Y^2)/a^2, q = (1 - e^2) Z^2 / a^2, r = (p + q - e^4)/6,
// R = e^2 sqrt(p q), the discriminant 8 r^3 + e^4 p q selects the branch:
//
// - Outside the evolute (discriminant > 0), the resolvent root is u = r +
//   (1/2) (S + R)^(2/3) + 2 r^2 (S + R)^(-2/3), S = sqrt(disc). This
//   single-cube-root form is algebraically identical to the symmetric
//   two-root form because (S + R)(S - R) = 8 r^3, and it is the one used
//   here. The (S - R)^(2/3) term of the symmetric form cancels
//   catastrophically near the evolute, while S + R only ever adds
//   nonnegative terms.
// - On or inside the evolute with q nonzero (discriminant <= 0), the
//   trigonometric form, through the angle beta = atan2(R, sqrt(-8 r^3)
//   + sqrt(-disc)), as u = -4 r sin(2 beta / 3) cos(pi/6 + 2 beta / 3).
//   The arctangent construction is the paper's accuracy-preserving
//   variant of the arcsine form.
// - The singular disc (q = 0 and p <= e^4, the equatorial disc of radius
//   a e^2 around the Earth's center, about 42.7 km for WGS 84) is
//   refused. The paper's own disc formulas return a double-signed
//   latitude there, because the disc is exactly where the nearest point
//   on the ellipsoid, and with it the geodetic latitude, stops being
//   unique. A single-valued conversion that picked a sign would return a
//   plausible coordinate carrying an unstated choice, so the engine
//   refuses with a typed out-of-domain error instead. Everywhere else, on
//   and off the Earth, the method is valid per the paper.
//
// The closing sequence is common to both computed branches:
//
//   v = sqrt(u^2 + e^4 q)            (positive by construction)
//   w = e^2 (u + v - q) / (2 v)
//   k = (u + v) / (sqrt(w^2 + u + v) + w)
//   D = k sqrt(X^2 + Y^2) / (k + e^2)
//   h = ((k + e^2 - 1) / k) sqrt(D^2 + Z^2)
//   phi = 2 atan2(Z, sqrt(D^2 + Z^2) + D)
//
// k is the paper's cancellation-avoiding rearrangement of sqrt(w^2 + u +
// v) - w, and the latitude is the half-angle form, stable at both poles.
// Longitude is atan2(Y, X), mathematically identical to the paper's
// branch formulas and total at the antimeridian in IEEE 754. On the
// polar axis (X = Y = 0) it yields the documented convention, longitude
// zero.
//
// # Near-surface height cancellation
//
// At the surface, k + e^2 - 1 vanishes, so h is a small difference of
// order-one quantities scaled by sqrt(D^2 + Z^2) (about the semi-major
// axis). Each rounding error in k therefore enters h at an absolute size
// of order a * ulp, a few nanometers. The demonstrated bound comes from
// the round-trip tests, where forward then inverse reproduces the point within
// 2e-8 m across the structured samples, poles and domain edges included.
// ===========================================================================

use crate::math;
use crate::method::{GeocentricDirection, GeocentricParams};
use crate::methods::mercator::wrap_degrees;

use super::KernelRefusal;

/// Degrees per radian, from the exact definition of the degree.
const DEGREES_PER_RADIAN: f64 = 180.0 / core::f64::consts::PI;

/// The stated reason for a latitude beyond the poles (D62). It is the
/// same inclusive boundary the Transverse Mercator states, with the
/// reason a conversion can give (the poles themselves convert; a value
/// beyond them is not a latitude at all).
pub(crate) const LATITUDE_DETAIL: &str = "latitudes must lie between -90 and 90 degrees inclusive; beyond them the value is not a \
     latitude";

/// The stated reason for the magnitude refusal (D62).
pub(crate) const MAGNITUDE_DETAIL: &str = "the coordinate magnitude exceeds the bound within which every intermediate of the \
     closed-form inverse is proven finite (2^168 times the semi-major axis, capped at 2^511 \
     meters)";

/// # The magnitude bound, and why every intermediate is finite under it
///
/// M = min(a 2^168, 2^511) meters, both branches exact (powers of two),
/// so the bound is pinned at a representable edge. M computes, and the next
/// representable magnitude refuses. The bound covers every Earth-relevant
/// coordinate by more than forty orders of magnitude.
///
/// Finiteness, with rho = M / a <= 2^168 and M <= 2^511, for
/// |X|, |Y|, |Z| <= M:
///
/// - Squares: X^2, Y^2, Z^2 <= M^2 <= 2^1022; X^2 + Y^2 <= 2^1023; and
///   d^2 + Z^2 <= 1.5 * 2^1023 below. All finite.
/// - Scaled: p = (X^2 + Y^2)/a^2 <= 2 rho^2 <= 2^337 and
///   q = (1 - e^2) Z^2 / a^2 <= rho^2 <= 2^336, so r <= 2^337,
///   8 r^3 <= 2^1013, p q <= 2^673, and disc <= 2^1014: finite with
///   2^10 of headroom.
/// - Roots: s = sqrt(disc) <= 2^507; `big_r` = e^2 sqrt(p q) <= 2^337;
///   cube = cbrt(s + `big_r`) <= 2^170; cr2 <= 2^340. On the cube branch
///   s >= sqrt(8 r^3), so cr2 >= 2 r and 2 r^2 / cr2 <= r: u <= 2^341.
///   On the trigonometric branch |u| <= 4 |r| <= 2^339.
/// - v = sqrt(u^2 + e^4 q) <= 2^342, and v >= |u| (its square adds a
///   nonnegative term), so every u/v ratio below is at most 1 and
///   w = e^2 (u + v - q)/(2 v) <= e^2 (1 + q/(2 v)) <= e^2 + sqrt(q)/2
///   <= 2^169: finite, with w^2 + u + v <= 2^343 under the square root.
/// - The k denominator sqrt(w^2 + u + v) + w is positive: u + v = 0
///   would need the origin, which the singular-disc refusal has already
///   taken, and k = (u + v)/(sqrt(w^2 + u + v) + w) <= sqrt(u + v)
///   <= 2^171.
/// - The tail: horizontal <= 2^511.5; d = k horizontal/(k + e^2)
///   <= horizontal; hypot = sqrt(d^2 + Z^2) <= 2^512. Outside the
///   singular disc, p > e^4 (that is the disc's radius), which bounds
///   u + v below by a fixed fraction of p + q and hence k below by a
///   positive constant times sqrt(p + q); since hypot is at most
///   a sqrt((p + q)/(1 - e^2)) up to a factor of two, the quotient
///   hypot/k is at most a constant multiple of a / sqrt(1 - e^2), and
///   h = (k + e^2 - 1)/k * hypot <= hypot + 2 a / sqrt(1 - e^2):
///   finite for every admitted ellipsoid (e^2 < 1).
///
/// Every step above is a monotone bound on an IEEE operation, so no
/// intermediate reaches infinity and no difference of infinities can
/// produce NaN; the executor's finiteness invariant remains behind this
/// argument as the backstop, not the substitute (D62). The method's
/// accuracy at M itself is asserted by the tests (round trip and
/// high-precision reference agreement at the edge).
#[inline]
fn magnitude_bound_m(semi_major_m: f64) -> f64 {
    // 2^168 and 2^511, exact.
    let scaled = semi_major_m * f64::from_bits(0x4A70_0000_0000_0000);
    let cap = f64::from_bits(0x5FE0_0000_0000_0000);
    if scaled < cap { scaled } else { cap }
}

/// The stated reason for the singular-disc refusal.
pub(crate) const SINGULAR_DISC: &str = "inside the singular disc (Z = 0, X^2 + Y^2 <= (a e^2)^2), \
     where geodetic latitude is not single-valued";

/// Applies the conversion in the direction the parameters state.
pub(crate) fn apply(params: &GeocentricParams, point: [f64; 3]) -> Result<[f64; 3], KernelRefusal> {
    match params.direction() {
        GeocentricDirection::GeographicToGeocentric => forward(params, point),
        GeocentricDirection::GeocentricToGeographic => inverse(params, point),
    }
}

/// The inverse direction of the same conversion, same ellipsoid.
pub(crate) fn inverted(params: &GeocentricParams) -> GeocentricParams {
    params.reversed()
}

/// Geographic (lon deg, lat deg, h m) to geocentric (X, Y, Z m).
///
/// # The angles are validated and wrapped before any arithmetic (D62)
///
/// A value beyond the poles is not a latitude and refuses with the
/// typed domain error, as the projection kernels refuse it. The
/// longitude is wrapped into (-180, 180] before conversion to radians.
/// A longitude already in that interval passes through untouched (the
/// shared wrapping formula is applied only outside it, because its
/// arithmetic can round an in-range value's lowest bits), so every
/// in-range input computes exactly as it would without the wrap, and
/// every trigonometric argument here is capped at pi. A longitude of
/// exactly -180 degrees takes the +180 convention (the same meridian;
/// the sign of Y's rounding-level residue follows the convention).
// The bindings mirror the Guidance Note's notation (a, e^2, nu, h), so
// the code reads against the cited formulas line for line.
#[allow(clippy::many_single_char_names)]
fn forward(params: &GeocentricParams, point: [f64; 3]) -> Result<[f64; 3], KernelRefusal> {
    let lat_deg = point[1];
    if crate::math::exact::fabs(lat_deg) > 90.0 {
        return Err(KernelRefusal::OutOfDomain {
            detail: LATITUDE_DETAIL,
        });
    }
    let a = params.semi_major_m();
    let e2 = params.eccentricity_squared();
    let lon = wrap_into_range(point[0]) / DEGREES_PER_RADIAN;
    let lat = lat_deg / DEGREES_PER_RADIAN;
    let h = point[2];
    let (sin_lat, cos_lat) = math::sin_cos(lat);
    let nu = a / math::exact::sqrt(1.0 - e2 * sin_lat * sin_lat);
    Ok([
        (nu + h) * cos_lat * math::cos(lon),
        (nu + h) * cos_lat * math::sin(lon),
        (nu * (1.0 - e2) + h) * sin_lat,
    ])
}

/// The longitude convention (D62) is the identity on (-180, 180] and
/// the shared wrap outside it, so in-range longitudes keep every bit.
#[inline]
fn wrap_into_range(lon_deg: f64) -> f64 {
    if lon_deg > 180.0 || lon_deg <= -180.0 {
        wrap_degrees(lon_deg)
    } else {
        lon_deg
    }
}

/// Geocentric (X, Y, Z m) to geographic (lon deg, lat deg, h m), by the
/// branch structure in the module header.
// The bindings mirror Vermeille's notation (p, q, r, u, v, w, k, D), so
// the code reads against the cited paper line for line.
#[allow(clippy::many_single_char_names)]
fn inverse(params: &GeocentricParams, point: [f64; 3]) -> Result<[f64; 3], KernelRefusal> {
    let a = params.semi_major_m();
    let e2 = params.eccentricity_squared();
    let e4 = e2 * e2;
    let [x, y, z] = point;
    // The magnitude domain, decided on the input before any arithmetic
    // (D62; the exact-input principle). The bound and its finiteness
    // argument live at `magnitude_bound_m`. The check is pinned at the
    // representable edge, so the bound computes and the next
    // representable magnitude refuses. The executor's finiteness
    // invariant stays the backstop behind this proof, never the
    // substitute for it.
    let bound = magnitude_bound_m(a);
    if crate::math::exact::fabs(x) > bound
        || crate::math::exact::fabs(y) > bound
        || crate::math::exact::fabs(z) > bound
    {
        return Err(KernelRefusal::OutOfDomain {
            detail: MAGNITUDE_DETAIL,
        });
    }
    let p = (x * x + y * y) / (a * a);
    let q = (1.0 - e2) * z * z / (a * a);
    let r = (p + q - e4) / 6.0;
    let big_r = e2 * math::exact::sqrt(p * q);
    let disc = 8.0 * r * r * r + e4 * p * q;

    let u = if disc > 0.0 {
        // Outside the evolute, the single-cube-root resolvent form.
        let s = math::exact::sqrt(disc);
        let cube = math::cbrt(s + big_r);
        let cr2 = cube * cube;
        r + 0.5 * cr2 + 2.0 * r * r / cr2
    } else if q != 0.0 {
        // On or inside the evolute, off the singular disc, the
        // trigonometric form through the accuracy-preserving arctangent.
        let beta = math::atan2(
            big_r,
            math::exact::sqrt(-8.0 * r * r * r) + math::exact::sqrt(-disc),
        );
        -4.0 * r
            * math::sin(2.0 * beta / 3.0)
            * math::cos(core::f64::consts::FRAC_PI_6 + 2.0 * beta / 3.0)
    } else {
        // The singular disc, the Earth's center included. Latitude is not
        // single-valued here, and a picked sign would be an unstated
        // choice. Refused.
        return Err(KernelRefusal::OutOfDomain {
            detail: SINGULAR_DISC,
        });
    };

    let v = math::exact::sqrt(u * u + e4 * q);
    let w = e2 * (u + v - q) / (2.0 * v);
    let k = (u + v) / (math::exact::sqrt(w * w + u + v) + w);
    let horizontal = math::exact::sqrt(x * x + y * y);
    let d = k * horizontal / (k + e2);
    let hypot = math::exact::sqrt(d * d + z * z);
    let h = (k + e2 - 1.0) / k * hypot;
    let lat = 2.0 * math::atan2(z, hypot + d);
    let lon = math::atan2(y, x);
    Ok([lon * DEGREES_PER_RADIAN, lat * DEGREES_PER_RADIAN, h])
}

// ===========================================================================
// In-range byte identity of the wrap (D62)
// ===========================================================================

#[cfg(test)]
mod tests {
    use super::wrap_into_range;

    /// The convention is the identity, bit for bit, on (-180, 180]. An
    /// in-range longitude reaches the kernel's arithmetic unchanged, so
    /// the convention leaves every in-range result unchanged (D62).
    #[test]
    fn geocentric_longitude_wrap_is_the_identity_in_range() {
        let mut lon = -179.95_f64;
        while lon <= 180.0 {
            assert_eq!(wrap_into_range(lon).to_bits(), lon.to_bits(), "at {lon}");
            lon += 0.05;
        }
        for lon in [
            180.0,
            179.999_999_999_999_97,
            -179.999_999_999_999_97,
            0.0,
            1.0e-300,
        ] {
            assert_eq!(wrap_into_range(lon).to_bits(), lon.to_bits(), "at {lon}");
        }
        // The convention points: -180 goes to +180, and whole turns
        // land inside the interval.
        assert_eq!(wrap_into_range(-180.0).to_bits(), 180.0_f64.to_bits());
        assert_eq!(wrap_into_range(540.0).to_bits(), 180.0_f64.to_bits());
        assert!(wrap_into_range(123.456 + 360.0) <= 180.0);
    }
}
