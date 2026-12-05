// src/axis.rs

//! Coordinate system axes.
//!
//! Axis order, direction, and unit are stated for every axis, always, and
//! there are no defaults. This prevents the two classic silent failures,
//! latitude/longitude order swapped between definitions that share a datum
//! (the same coordinates, meaning a point hundreds of kilometers away),
//! and a length unit assumed where the definition uses a different foot.
//!
//! Validation at coordinate-system construction checks arity (2 or 3
//! axes), the unit kind each axis direction requires, and duplicate
//! directions. It does not check direction *combinations* beyond that.

use alloc::borrow::Cow;
use alloc::vec::Vec;

use crate::error::ConstructionError;
use crate::unit::{Unit, UnitKind};

// ===========================================================================
// AxisDirection
// ===========================================================================

/// The direction a coordinate axis points.
///
/// Non-exhaustive: further directions exist in registry data (south-west,
/// clockwise bearings), so more variants may be added. Treat an
/// unrecognized variant as a direction you do not know how to interpret.
/// Refuse, never assume an orientation.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum AxisDirection {
    /// North.
    North,
    /// East.
    East,
    /// South.
    South,
    /// West.
    West,
    /// Up (away from the Earth's center).
    Up,
    /// Down (toward the Earth's center).
    Down,
    /// Geocentric X: from the Earth's center toward the intersection of
    /// equator and prime meridian.
    GeocentricX,
    /// Geocentric Y: from the Earth's center toward 90° east on the
    /// equator.
    GeocentricY,
    /// Geocentric Z: from the Earth's center toward the north pole.
    GeocentricZ,
}

impl AxisDirection {
    /// The unit kind an axis pointing this way must carry, angular for the
    /// compass directions of an ellipsoidal system's horizontal axes and
    /// linear for vertical and geocentric directions.
    const fn ellipsoidal_unit_kind(self) -> UnitKind {
        match self {
            AxisDirection::North
            | AxisDirection::East
            | AxisDirection::South
            | AxisDirection::West => UnitKind::Angular,
            AxisDirection::Up
            | AxisDirection::Down
            | AxisDirection::GeocentricX
            | AxisDirection::GeocentricY
            | AxisDirection::GeocentricZ => UnitKind::Linear,
        }
    }
}

// ===========================================================================
// Axis
// ===========================================================================

/// One coordinate axis, direction plus unit. Order is carried by the
/// axis's position in its coordinate system. Position 0 is the first
/// coordinate, and nothing reorders it.
#[derive(Clone, Debug)]
pub struct Axis {
    direction: AxisDirection,
    unit: Unit,
}

impl Axis {
    /// Builds an axis from a direction and a unit. (The unit was validated
    /// at its own construction; whether its *kind* fits this direction is
    /// checked when the axis enters a coordinate system, where the
    /// system's kind is known.)
    #[must_use]
    pub const fn new(direction: AxisDirection, unit: Unit) -> Self {
        Self { direction, unit }
    }

    /// The axis direction.
    #[must_use]
    pub const fn direction(&self) -> AxisDirection {
        self.direction
    }

    /// The axis unit.
    #[must_use]
    pub fn unit(&self) -> &Unit {
        &self.unit
    }
}

// ===========================================================================
// Coordinate systems
// ===========================================================================

/// An ellipsoidal coordinate system of exactly 2 or 3 axes, each
/// compass axis angular, any vertical axis linear, and no duplicate
/// directions.
#[derive(Clone, Debug)]
pub struct EllipsoidalCs {
    axes: Cow<'static, [Axis]>,
}

impl EllipsoidalCs {
    /// Builds an ellipsoidal coordinate system from its axes, in
    /// coordinate order.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::AxisArity`] unless there are exactly 2 or 3
    ///   axes.
    /// - [`ConstructionError::UnitKindMismatch`] when an axis's unit kind
    ///   does not match its direction (compass directions require angular
    ///   units; vertical and geocentric directions require linear units).
    /// - [`ConstructionError::DuplicateAxisDirection`] when two axes share
    ///   a direction.
    pub fn new(axes: Vec<Axis>) -> Result<Self, ConstructionError> {
        match validate_axes(&axes, AxisRule::Ellipsoidal) {
            Ok(()) => Ok(Self {
                axes: Cow::Owned(axes),
            }),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`EllipsoidalCs::new`]: the same validator
    /// on a `'static` axis slice, panicking on a rule violation so that,
    /// inside a `const` evaluation, an invalid entry is a compile error.
    /// Reachable only through the catalog's `catalog_entry!` confinement.
    pub(crate) const fn new_static(axes: &'static [Axis]) -> Self {
        match validate_axes(axes, AxisRule::Ellipsoidal) {
            Ok(()) => Self {
                axes: Cow::Borrowed(axes),
            },
            Err(_) => panic!("invalid core catalog entry: EllipsoidalCs"),
        }
    }

    /// The axes, in coordinate order.
    #[must_use]
    pub fn axes(&self) -> &[Axis] {
        &self.axes
    }

    /// Number of axes (2 or 3).
    #[must_use]
    pub fn dimension(&self) -> usize {
        self.axes.len()
    }
}

/// A Cartesian coordinate system of exactly 2 or 3 axes, every unit
/// linear, and no duplicate directions. Used by projected and geocentric
/// systems.
#[derive(Clone, Debug)]
pub struct CartesianCs {
    axes: Cow<'static, [Axis]>,
}

impl CartesianCs {
    /// Builds a Cartesian coordinate system from its axes, in coordinate
    /// order.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::AxisArity`] unless there are exactly 2 or 3
    ///   axes.
    /// - [`ConstructionError::UnitKindMismatch`] when an axis's unit is
    ///   not linear.
    /// - [`ConstructionError::DuplicateAxisDirection`] when two axes share
    ///   a direction.
    pub fn new(axes: Vec<Axis>) -> Result<Self, ConstructionError> {
        match validate_axes(&axes, AxisRule::Cartesian) {
            Ok(()) => Ok(Self {
                axes: Cow::Owned(axes),
            }),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`CartesianCs::new`]; see
    /// [`EllipsoidalCs::new_static`].
    pub(crate) const fn new_static(axes: &'static [Axis]) -> Self {
        match validate_axes(axes, AxisRule::Cartesian) {
            Ok(()) => Self {
                axes: Cow::Borrowed(axes),
            },
            Err(_) => panic!("invalid core catalog entry: CartesianCs"),
        }
    }

    /// The axes, in coordinate order.
    #[must_use]
    pub fn axes(&self) -> &[Axis] {
        &self.axes
    }

    /// Number of axes (2 or 3).
    #[must_use]
    pub fn dimension(&self) -> usize {
        self.axes.len()
    }
}

// ===========================================================================
// Shared validation
// ===========================================================================

/// # The two unit-kind rules are a closed enum, not a closure
///
/// The validator is one `const fn` shared by the runtime constructors and
/// the compile-time `_static` twins, so the rule a system applies is named
/// by this crate-private enum instead of a closure (`const fn` takes no
/// closures). Ellipsoidal systems require angular units on compass axes
/// and linear units on vertical and geocentric axes; Cartesian systems
/// require linear units everywhere.
#[derive(Clone, Copy)]
enum AxisRule {
    Ellipsoidal,
    Cartesian,
}

impl AxisRule {
    const fn expected_kind(self, direction: AxisDirection) -> UnitKind {
        match self {
            AxisRule::Ellipsoidal => direction.ellipsoidal_unit_kind(),
            AxisRule::Cartesian => UnitKind::Linear,
        }
    }

    const fn field(self) -> &'static str {
        match self {
            AxisRule::Ellipsoidal => "ellipsoidal axis unit",
            AxisRule::Cartesian => "Cartesian axis unit",
        }
    }
}

const fn validate_axes(axes: &[Axis], rule: AxisRule) -> Result<(), ConstructionError> {
    if axes.len() < 2 || axes.len() > 3 {
        return Err(ConstructionError::AxisArity {
            expected_min: 2,
            expected_max: 3,
            got: axes.len(),
        });
    }
    let mut index = 0;
    while index < axes.len() {
        let expected = rule.expected_kind(axes[index].direction);
        // Derived `==` is not callable in `const fn`; `matches!` on the
        // pair compares the same discriminants.
        let matches_kind = matches!(
            (axes[index].unit.kind(), expected),
            (UnitKind::Angular, UnitKind::Angular) | (UnitKind::Linear, UnitKind::Linear)
        );
        if !matches_kind {
            return Err(ConstructionError::UnitKindMismatch {
                field: rule.field(),
                axis: Some(index),
                expected,
            });
        }
        index += 1;
    }
    let mut index = 1;
    while index < axes.len() {
        let mut earlier = 0;
        while earlier < index {
            if axes[earlier].direction as u8 == axes[index].direction as u8 {
                return Err(ConstructionError::DuplicateAxisDirection {
                    direction: axes[index].direction,
                });
            }
            earlier += 1;
        }
        index += 1;
    }
    Ok(())
}
