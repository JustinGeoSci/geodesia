// src/methods/axis_order.rs

//! Kernels for the registered axis operations.
//!
//! Each kernel moves or negates stored values; no arithmetic beyond
//! negation touches a coordinate, so every operation is exact, bit for
//! bit, and self-inverse:
//!
//! - the 2D swap exchanges the two components (EPSG:9843's permutation
//!   matrix applied literally);
//! - the geographic 3D horizontal swap exchanges the first two components
//!   and keeps the third (EPSG:9844);
//! - the height-depth flip negates the third component (EPSG:1068), `-0.0`
//!   arising from `0.0` as IEEE 754 defines, which compares equal to it.

use crate::method::AxisOrderConfig;

/// Applies a configuration. Exact, because components are moved or
/// negated, never computed. The configurations touch only the components
/// their registered arity names, which step construction has already
/// validated.
pub(crate) fn apply(config: AxisOrderConfig, point: [f64; 3]) -> [f64; 3] {
    match config {
        // The 2D swap and the geographic-3D horizontal swap exchange the
        // first two components; the 2D case never reads the third, so one
        // arm serves both, deliberately.
        AxisOrderConfig::Swap2D | AxisOrderConfig::GeographicSwap3D => {
            [point[1], point[0], point[2]]
        }
        AxisOrderConfig::HeightDepthFlip => [point[0], point[1], -point[2]],
    }
}

/// Each registered configuration is its own exact inverse. Applying it
/// twice is the identity on every component, bit for bit (negation is
/// exact, and double negation restores the original bits; `-0.0` returns
/// to `0.0`).
pub(crate) fn inverted(config: AxisOrderConfig) -> AxisOrderConfig {
    config
}
