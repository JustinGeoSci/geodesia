// src/math.rs

//! # Every elementary function in the engine goes through this module
//!
//! The engine must return identical results on every platform for the
//! same input, catalog version, grid set, and math library version. The
//! standard library's transcendental methods call each platform's math
//! library, and those libraries round the last bit differently. Every
//! function here instead comes from a correctly rounded, `no_std` library
//! whose results depend only on the argument. A correctly rounded result
//! is unique, so it is the same on every target, at every optimization
//! level, and with every toolchain.
//!
//! Kernels call `math::sin(x)`, never `x.sin()`. A lint (`clippy.toml`,
//! `disallowed-methods`) refuses the standard methods everywhere in the
//! crate, along with `powi` and `mul_add`. The exact operations (square
//! root, rounding, sign transfer, minimum, maximum, the remainder,
//! absolute value, and clamping) come through the [`exact`] submodule.
//!
//! # Thirteen functions are proven correctly rounded
//!
//! `sin`, `cos`, `sin_cos`, `tan`, `atan`, `sinh`, `cosh`, `tanh`,
//! `asinh`, `atanh`, `exp`, `hypot`, and `cbrt` return the exact value
//! rounded once to the nearest double, over each function's whole
//! domain. The proof is the library's own, function by function. The
//! comparison suite re-checks every one against 250-bit reference tables
//! and requires half an ulp at every table point.
//!
//! # `atan2` is proven faithful and measured correctly rounded
//!
//! `atan2`'s error is proven below one ulp. Its fast path carries a
//! proven bound with a proven rounding test, and its accurate path
//! carries a proven budget below 2^-290 relative. Correct rounding is
//! proven for every special value, for four closed regimes, and wherever
//! y/x is exactly a double with x > 0. Elsewhere it holds on every known
//! hard case, and the chance that some input misrounds is estimated
//! below 2^-100. That last figure is an estimate, not a proof, so the
//! comparison suite holds `atan2` to one ulp. A misrounding, if one
//! exists, moves a longitude or latitude by one ulp, far below a
//! millimeter.

pub(crate) mod exact;

use elementa::f64 as ef;

/// Sine of an angle in radians, correctly rounded over the whole range.
#[inline]
pub(crate) fn sin(x: f64) -> f64 {
    ef::sin(x)
}

/// Cosine of an angle in radians, correctly rounded over the whole range.
#[inline]
pub(crate) fn cos(x: f64) -> f64 {
    ef::cos(x)
}

/// Sine and cosine of one angle from one argument reduction. Each
/// component is bit for bit equal to [`sin`] and [`cos`].
#[inline]
pub(crate) fn sin_cos(x: f64) -> (f64, f64) {
    ef::sincos(x)
}

/// Tangent of an angle in radians, correctly rounded over the whole range.
#[inline]
pub(crate) fn tan(x: f64) -> f64 {
    ef::tan(x)
}

/// Arctangent in radians, in [-pi/2, pi/2]; full domain.
#[inline]
pub(crate) fn atan(x: f64) -> f64 {
    ef::atan(x)
}

/// Four-quadrant arctangent of y/x in radians, in [-pi, pi], with the
/// IEEE 754 zero, infinity, and NaN conventions. The sign of a zero `y`
/// decides the sign of the result at `x < 0`, which is how a longitude on
/// the antimeridian keeps its sign; `atan2(+-0, +-0)` is a signed zero,
/// which gives the polar-axis longitude its documented value, zero.
/// Faithful, proven; correctly rounded on every known hard case (see the
/// module documentation).
#[inline]
pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    ef::empirical::atan2(y, x)
}

/// Hyperbolic sine; full domain, saturating exactly where the true value
/// passes the largest double.
#[inline]
pub(crate) fn sinh(x: f64) -> f64 {
    ef::sinh(x)
}

/// Hyperbolic cosine; full domain.
#[inline]
pub(crate) fn cosh(x: f64) -> f64 {
    ef::cosh(x)
}

/// Hyperbolic tangent; full domain, exactly +-1 from saturation.
#[inline]
pub(crate) fn tanh(x: f64) -> f64 {
    ef::tanh(x)
}

/// Inverse hyperbolic sine; full domain.
#[inline]
pub(crate) fn asinh(x: f64) -> f64 {
    ef::asinh(x)
}

/// Inverse hyperbolic tangent. `atanh(+-1)` is +-infinity and arguments
/// beyond are NaN; no engine kernel passes an argument whose magnitude
/// reaches 1 (each passes e times a sine, with e at most 0.12).
#[inline]
pub(crate) fn atanh(x: f64) -> f64 {
    ef::atanh(x)
}

/// The exponential function. It saturates to +infinity and +0, which are
/// the correct roundings there.
#[inline]
pub(crate) fn exp(x: f64) -> f64 {
    ef::exp(x)
}

/// The natural logarithm, correctly rounded (the library's proven `log`,
/// not an `empirical` function). The Lambert Conic Conformal reverse with
/// an apex origin is its caller (D74).
#[inline]
pub(crate) fn ln(x: f64) -> f64 {
    ef::log(x)
}

/// e^x - 1, correctly rounded, with full relative precision near zero
/// (the library's proven `expm1`, not an `empirical` function). The
/// Lambert Conic Conformal forward northing is its caller (D87): the
/// radius difference equals the reference radius times `expm1` of the
/// scaled isometric-latitude difference, so its error scales with the
/// grid distance itself rather than with the radii, which are of size
/// about the semi-major axis over the cone constant.
#[inline]
pub(crate) fn expm1(x: f64) -> f64 {
    ef::expm1(x)
}

/// log(1 + x), correctly rounded, with full relative precision near zero
/// (the library's proven `log1p`, not an `empirical` function). The
/// Lambert Conic Conformal cone constant and reverse are its callers.
/// Each evaluates the logarithm of a ratio near 1 through the ratio's
/// exactly computed excess over 1, so the logarithm's error is the rounding
/// of that excess, not the cancellation of two logarithms.
#[inline]
pub(crate) fn log1p(x: f64) -> f64 {
    ef::log1p(x)
}

/// The hypotenuse sqrt(x^2 + y^2), without intermediate overflow or
/// underflow. An infinite component gives +infinity even beside NaN.
#[inline]
pub(crate) fn hypot(x: f64, y: f64) -> f64 {
    ef::hypot(x, y)
}

/// The cube root, defined for every finite argument, negative included.
#[inline]
pub(crate) fn cbrt(x: f64) -> f64 {
    ef::cbrt(x)
}
