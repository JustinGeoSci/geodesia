// src/methods/unit_convert.rs

//! Kernel for per-axis unit conversion.
//!
//! Each component converts as `value * from_factor / to_factor`, the
//! factors being the vetted base-unit factors the [`crate::unit::Unit`]
//! values carry, never raw literals. The computation is one multiplication
//! and one division, each rounding at most 0.5 ulp, so a single conversion
//! is within 2 rounding steps of exact and a forward-inverse round trip is
//! within 4; the identity pair (equal units) divides a value by its own
//! factor's product, which the kernel short-circuits to the untouched
//! value so an identity conversion is exact, bit for bit.
//!
//! Multiply-then-divide is used, in this order, rather than a precomputed
//! ratio. With a precomputed `from/to` the identity pair would still round
//! twice, and the order is part of the documented behavior. A value large
//! enough that the intermediate product exceeds f64 range produces a
//! non-finite component, and the pipeline executor's finiteness invariant
//! turns that into the typed per-point error, so no non-finite value can
//! leave the engine.

use crate::method::{PipelineConstructionError, UnitConversionParams};

/// Applies the per-axis pairs to the meaningful components.
pub(crate) fn apply(params: &UnitConversionParams, point: [f64; 3], dimension: usize) -> [f64; 3] {
    let mut out = point;
    for (index, (from, to)) in params.pairs().iter().enumerate().take(dimension) {
        if from == to {
            // The identity conversion is exact by construction.
            continue;
        }
        out[index] = point[index] * from.base_factor() / to.base_factor();
    }
    out
}

/// The exact inverse, with every pair swapped. The swapped pairs re-run
/// the same validation as any caller-built parameters (no construction
/// path bypasses it). With the same count and the same kinds as the
/// validated originals it cannot fail, and the fallible shape propagates
/// rather than papering over that claim.
pub(crate) fn inverted(
    params: &UnitConversionParams,
) -> Result<UnitConversionParams, PipelineConstructionError> {
    UnitConversionParams::new(
        params
            .pairs()
            .iter()
            .map(|(from, to)| (to.clone(), from.clone()))
            .collect(),
    )
}
