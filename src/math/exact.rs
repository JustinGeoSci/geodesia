// src/math/exact.rs

//! # Every exact operation the engine uses comes from this module
//!
//! `core` does not provide `sqrt`, `copysign`, `max`, `min`, or
//! `rem_euclid` on `f64` in a `no_std` build, and its `abs` and `clamp`
//! have counterparts here too. This module takes all seven from the same
//! correctly rounded library as the elementary functions. Each is exact or
//! correctly rounded, so each result is unique and identical on every
//! target. The comparison suite proves bit identity with the standard
//! library's method on every input class the engine's call sites present,
//! and names the two places where the library's rule is deliberately
//! stricter than the standard library's (signed zeros in `fmax`, `fmin`,
//! and `clamp`).
//!
//! A lint (`clippy.toml`, `disallowed-methods`) refuses the standard `f64`
//! methods for these operations everywhere in the crate, so every call
//! site goes through this one spelling.

use elementa::f64 as ef;

/// The math library version every published figure was measured with.
/// The comparison suite reads it for the math stamp and checks it against
/// the workspace lock. The library target has no runtime reader, hence the
/// dead-code allowance.
#[allow(dead_code)]
pub(crate) const ELEMENTA_VERSION: &str = "0.1.3";

/// Square root, correctly rounded, as IEEE 754 requires of every `sqrt`.
#[inline]
#[must_use]
pub(crate) const fn sqrt(x: f64) -> f64 {
    ef::sqrt(x)
}

/// The magnitude of `x` with the sign of `y`. A bit operation, exact.
#[inline]
#[must_use]
pub(crate) const fn copysign(x: f64, y: f64) -> f64 {
    ef::copysign(x, y)
}

/// The absolute value, `x` with its sign bit cleared. A bit operation,
/// exact, and bit for bit equal to `core`'s `f64::abs` on every input,
/// NaN payloads included.
#[inline]
#[must_use]
pub(crate) const fn fabs(x: f64) -> f64 {
    ef::fabs(x)
}

/// The larger of two values. A single NaN operand is dropped in favor of
/// the number, as `f64::max` documents, and `-0.0` orders below `+0.0`,
/// so the larger of the two zeros is always `+0.0`.
///
/// # Mixed-sign zeros have one answer on every platform
///
/// The standard library does not define `max(+0.0, -0.0)`. Either operand
/// may come back, and the platform's instruction decides. The fixed
/// ordering here closes that gap, and on every other input the result is
/// bit-identical to the standard library's. Of the engine's call sites,
/// only the composed-extent intersection can present mixed zeros (two step
/// extents sharing an edge at 0.0 and -0.0). There the fixed rule makes
/// the composed extent, and the "area of use" line rendered from it,
/// deterministic. Which points a step accepts never depends on it, because
/// each step checks its own extent and comparisons treat the two zeros as
/// equal. The ensemble-accuracy maximum cannot reach the case, because it
/// compares strictly positive accuracies against a `+0.0` default.
#[inline]
#[must_use]
pub(crate) const fn fmax(x: f64, y: f64) -> f64 {
    ef::fmax(x, y)
}

/// The smaller of two values. A single NaN operand is dropped in favor of
/// the number, as `f64::min` documents, and `-0.0` orders below `+0.0`,
/// so the smaller of the two zeros is always `-0.0`. The standard library
/// leaves `min(+0.0, -0.0)` to the platform; the fixed ordering closes
/// that gap, as [`fmax`] explains, and the composed-extent intersection is
/// again the only call site that can present mixed zeros.
#[inline]
#[must_use]
pub(crate) const fn fmin(x: f64, y: f64) -> f64 {
    ef::fmin(x, y)
}

/// The least nonnegative remainder of `x` modulo `y`, in [0, |y|],
/// correctly rounded. It is `f64::rem_euclid`'s formula computed exactly,
/// and its bits equal the standard library's for every non-NaN result,
/// `rem_euclid(-0.0, y) = -0.0` included. It can round up to |y| when a
/// tiny negative remainder is added to |y|. None of the engine's call
/// sites reaches that case. The two longitude wraps add 180 or 540 first,
/// and the pipeline's unit wrap handles only magnitudes above 1e15.
#[inline]
#[must_use]
pub(crate) const fn rem_euclid(x: f64, y: f64) -> f64 {
    ef::rem_euclid(x, y)
}

/// `x` restricted to the closed interval [lo, hi]. Always one of `x`, `lo`,
/// and `hi`, bit for bit, so it is exact. Unlike `core`'s `f64::clamp`, it
/// never panics. An empty interval or a NaN argument gives NaN. It also
/// orders `-0.0` below `+0.0`, so `clamp(-0.0, +0.0, 1.0)` is `+0.0`
/// where `core` returns `-0.0`.
///
/// The engine has no clamp call site today. The function is here so the
/// first one takes this rule, and the crate lint refuses `core`'s
/// `f64::clamp` so it cannot take the other; the comparison suite tests it
/// against `core`'s on every input class where the two agree.
#[allow(dead_code)]
#[inline]
#[must_use]
pub(crate) const fn clamp(x: f64, lo: f64, hi: f64) -> f64 {
    ef::clamp(x, lo, hi)
}
