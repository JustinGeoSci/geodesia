// src/methods/mod.rs

//! The method kernels.
//!
//! Each method's computation lives in its own module behind one uniform
//! crate-internal signature, dispatched by exhaustive matching, so the
//! compiler proves every method handled in every facility. A kernel
//! application is total over finite input for the structural methods; the
//! pipeline executor, not the kernel, enforces the finiteness invariant on
//! every output.

use crate::math;
use crate::method::{Method, PipelineConstructionError};

mod axis_order;
pub(crate) mod geocentric;
mod helmert;
pub(crate) mod lcc;
pub(crate) mod mercator;
mod tm;
mod unit_convert;

/// A kernel's typed refusal, for a point outside the method's published
/// domain. It is knowable before computing and stated with the published
/// boundary, and is distinct from the executor's finiteness invariant,
/// which guards the number format after computing.
#[derive(Clone, Copy, Debug)]
pub(crate) enum KernelRefusal {
    /// The point lies outside the method's documented domain.
    OutOfDomain {
        /// The published boundary, as rendered in the typed error.
        detail: &'static str,
    },
    /// The point's defining quantity lies beyond the range over which the
    /// method's result is characterized. The input is valid and
    /// mathematically defined but has no demonstrated accuracy, and an
    /// uncharacterized result is never returned as though it had one.
    OutsideCharacterizedRange {
        /// The refusing method's identity.
        method: &'static str,
        /// The bounded quantity, by name.
        quantity: &'static str,
        /// The value the point presented, in the quantity's units.
        value: f64,
        /// The largest characterized value, in the same units.
        maximum: f64,
    },
}

/// # The isometric-latitude evaluation, shared by every conformal kernel
///
/// psi(t, s) = asinh(t) - e atanh(e s) on the tangent t and sine s of the
/// latitude, the isometric (conformal) latitude argument of Guidance Note
/// 7-2's conformal projections. The Transverse Mercator's Q, its origin
/// arc, and both Mercator forwards' psi all evaluate exactly this
/// expression, through exactly this function. The evaluation form is proven
/// at each caller. The Transverse Mercator header proves it against the
/// note's conformal-latitude statement, and the Mercator kernel proves it
/// against the note's logarithmic statement, identity by identity.
///
/// # The arguments are the caller's choice of evaluation form
///
/// The Transverse Mercator and its origin arc pass (tan lat, sin lat)
/// computed at the latitude in radians. The Mercator forwards pass
/// (1 / tan d, cos d) on the colatitude d = 90 - |lat| degrees when
/// |lat| >= 45, which evaluates the same mathematical function through
/// the exact cofunction identities tan lat = 1 / tan d and
/// sin lat = cos d, proven at `mercator::isometric_psi`; the sign is
/// theirs to apply outside. Every caller keeps its tangent argument
/// finite and its sine argument within [-1, 1], so the expression is
/// total here. asinh is total, and |e s| <= e < 1 keeps atanh inside
/// its open domain.
#[inline]
pub(crate) fn isometric_from_trig(tangent: f64, sine: f64, eccentricity: f64) -> f64 {
    math::asinh(tangent) - eccentricity * math::atanh(eccentricity * sine)
}

/// Applies a method to one point, given as the padded component array and
/// its meaningful dimension. Components at and beyond `dimension` are
/// never read and are returned as given. A refusal is the method's own
/// domain speaking; the structural methods are total over finite input.
pub(crate) fn apply(
    method: &Method,
    point: [f64; 3],
    dimension: usize,
) -> Result<[f64; 3], KernelRefusal> {
    match method {
        Method::AxisOrderChange(config) => Ok(axis_order::apply(*config, point)),
        Method::UnitConversion(params) => Ok(unit_convert::apply(params, point, dimension)),
        Method::GeographicGeocentric(params) => geocentric::apply(params, point),
        Method::GeocentricTranslations(params) => Ok(helmert::apply_translations(params, point)),
        Method::PositionVectorTransformation(params) => {
            Ok(helmert::apply_position_vector(params, point))
        }
        Method::CoordinateFrameRotation(params) => {
            Ok(helmert::apply_coordinate_frame(params, point))
        }
        Method::MercatorVariantA(params) => mercator::apply_variant_a(params, point),
        Method::PopularVisualisationPseudoMercator(params) => {
            mercator::apply_web_mercator(params, point)
        }
        Method::TransverseMercator(params) => tm::apply_transverse_mercator(params, point),
        Method::LambertConicConformal2Sp(params) | Method::LambertConicConformal1Sp(params) => {
            lcc::apply_lambert_conic(params, point)
        }
    }
}

/// The method's exact inverse. Every method is invertible; the `Result`
/// here carries the inverse parameters through the same validation every
/// construction path runs.
pub(crate) fn inverted(method: &Method) -> Result<Method, PipelineConstructionError> {
    Ok(match method {
        Method::AxisOrderChange(config) => Method::AxisOrderChange(axis_order::inverted(*config)),
        Method::UnitConversion(params) => Method::UnitConversion(unit_convert::inverted(params)?),
        Method::GeographicGeocentric(params) => {
            Method::GeographicGeocentric(geocentric::inverted(params))
        }
        // Sign reversal is exact for the translations and is their
        // inverse. The 7-parameter inverse is the exact solve of the
        // forward system, so `reversed()` flips the direction
        // flag and keeps the declared forward parameters.
        Method::GeocentricTranslations(params) => Method::GeocentricTranslations(params.reversed()),
        Method::PositionVectorTransformation(params) => {
            Method::PositionVectorTransformation(params.reversed())
        }
        Method::CoordinateFrameRotation(params) => {
            Method::CoordinateFrameRotation(params.reversed())
        }
        // A projection inverts by swapping its declared direction; both
        // directions live under the one method identity.
        Method::MercatorVariantA(params) => Method::MercatorVariantA(params.reversed()),
        Method::PopularVisualisationPseudoMercator(params) => {
            Method::PopularVisualisationPseudoMercator(params.reversed())
        }
        Method::TransverseMercator(params) => Method::TransverseMercator(params.reversed()),
        Method::LambertConicConformal2Sp(params) => {
            Method::LambertConicConformal2Sp(params.reversed())
        }
        Method::LambertConicConformal1Sp(params) => {
            Method::LambertConicConformal1Sp(params.reversed())
        }
    })
}
