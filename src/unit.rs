// src/unit.rs

//! Units of measure.
//!
//! A unit is never implicit in this crate. Every axis, every prime-meridian
//! longitude, and every conversion parameter carries its unit as a value. A
//! [`Unit`] pairs an identity with the exact conversion factor to its
//! kind's base unit (radian, meter, or unity), so two units that merely
//! look alike, the US survey foot (exactly 1200/3937 m) and the
//! international foot (exactly 0.3048 m), are distinct values that cannot
//! be conflated.

pub mod sexagesimal;

pub use sexagesimal::{Packing, SexagesimalError, decode_sexagesimal};

use core::fmt;

use crate::authority::ObjectId;
use crate::error::ConstructionError;

// ===========================================================================
// UnitKind
// ===========================================================================

/// The measurement kind of a unit.
///
/// Non-exhaustive: more kinds may be added. Treat an unrecognized variant
/// as a kind you do not know how to convert. Refuse, never assume a base
/// unit for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum UnitKind {
    /// An angle; base unit is the radian.
    Angular,
    /// A length; base unit is the meter.
    Linear,
    /// A dimensionless scale; base unit is unity.
    Scale,
    /// A time; base unit is the second.
    Time,
}

impl fmt::Display for UnitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            UnitKind::Angular => "angular",
            UnitKind::Linear => "linear",
            UnitKind::Scale => "scale",
            UnitKind::Time => "time",
        };
        f.write_str(name)
    }
}

// ===========================================================================
// UnitDef
// ===========================================================================

/// The payload of a [`Unit`], an identity plus the exact factor to the
/// kind's base unit.
#[derive(Clone, PartialEq, Debug)]
pub struct UnitDef {
    id: ObjectId,
    base_factor: f64,
}

impl UnitDef {
    /// The unit's identity.
    #[must_use]
    pub fn id(&self) -> &ObjectId {
        &self.id
    }

    /// Base units per one of this unit (radians, meters, or unity per
    /// unit, depending on the kind). Always finite and positive.
    #[must_use]
    pub fn base_factor(&self) -> f64 {
        self.base_factor
    }
}

// ===========================================================================
// Unit
// ===========================================================================

/// A unit of measure, with kind, identity, and exact base-unit factor.
///
/// Non-exhaustive: more kinds may be added. Treat an unrecognized variant
/// as a unit you do not know how to convert. Refuse, never guess.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum Unit {
    /// An angular unit; the payload factor is radians per unit.
    Angular(UnitDef),
    /// A linear unit; the payload factor is meters per unit.
    Linear(UnitDef),
    /// A scale unit; the payload factor is units of unity per unit.
    Scale(UnitDef),
    /// A time unit; the payload factor is seconds per unit.
    Time(UnitDef),
}

impl Unit {
    /// Builds an angular unit from radians per unit.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::NonFiniteValue`] or
    /// [`ConstructionError::NonPositiveValue`] when the factor is not a
    /// finite, strictly positive number.
    pub fn angular(id: ObjectId, radians_per_unit: f64) -> Result<Self, ConstructionError> {
        validated(id, radians_per_unit, "radians per unit").map(Unit::Angular)
    }

    /// Builds a linear unit from meters per unit.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::NonFiniteValue`] or
    /// [`ConstructionError::NonPositiveValue`] when the factor is not a
    /// finite, strictly positive number.
    pub fn linear(id: ObjectId, meters_per_unit: f64) -> Result<Self, ConstructionError> {
        validated(id, meters_per_unit, "meters per unit").map(Unit::Linear)
    }

    /// Builds a scale unit from units of unity per unit.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::NonFiniteValue`] or
    /// [`ConstructionError::NonPositiveValue`] when the factor is not a
    /// finite, strictly positive number.
    pub fn scale(id: ObjectId, unity_per_unit: f64) -> Result<Self, ConstructionError> {
        validated(id, unity_per_unit, "unity per unit").map(Unit::Scale)
    }

    /// Builds a time unit from seconds per unit.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::NonFiniteValue`] or
    /// [`ConstructionError::NonPositiveValue`] when the factor is not a
    /// finite, strictly positive number.
    pub fn time(id: ObjectId, seconds_per_unit: f64) -> Result<Self, ConstructionError> {
        validated(id, seconds_per_unit, "seconds per unit").map(Unit::Time)
    }

    /// The compile-time twin of [`Unit::angular`]: the same validator,
    /// panicking on a rule violation so that, inside a `const`
    /// evaluation, an invalid entry is a compile error. Reachable only
    /// through the catalog's `catalog_entry!` confinement.
    pub(crate) const fn angular_static(id: ObjectId, radians_per_unit: f64) -> Self {
        match check_factor(radians_per_unit, "radians per unit") {
            Ok(()) => Unit::Angular(UnitDef {
                id,
                base_factor: radians_per_unit,
            }),
            Err(_) => panic!("invalid core catalog entry: Unit"),
        }
    }

    /// The compile-time twin of [`Unit::linear`]; see
    /// [`Unit::angular_static`].
    pub(crate) const fn linear_static(id: ObjectId, meters_per_unit: f64) -> Self {
        match check_factor(meters_per_unit, "meters per unit") {
            Ok(()) => Unit::Linear(UnitDef {
                id,
                base_factor: meters_per_unit,
            }),
            Err(_) => panic!("invalid core catalog entry: Unit"),
        }
    }

    /// The compile-time twin of [`Unit::scale`]; see
    /// [`Unit::angular_static`].
    pub(crate) const fn scale_static(id: ObjectId, unity_per_unit: f64) -> Self {
        match check_factor(unity_per_unit, "unity per unit") {
            Ok(()) => Unit::Scale(UnitDef {
                id,
                base_factor: unity_per_unit,
            }),
            Err(_) => panic!("invalid core catalog entry: Unit"),
        }
    }

    /// The unit's measurement kind.
    #[must_use]
    pub const fn kind(&self) -> UnitKind {
        match self {
            Unit::Angular(_) => UnitKind::Angular,
            Unit::Linear(_) => UnitKind::Linear,
            Unit::Scale(_) => UnitKind::Scale,
            Unit::Time(_) => UnitKind::Time,
        }
    }

    /// The unit's identity.
    #[must_use]
    pub const fn id(&self) -> &ObjectId {
        &self.def().id
    }

    /// Base units per one of this unit (radians, meters, or unity per
    /// unit, depending on the kind). Always finite and positive.
    #[must_use]
    pub fn base_factor(&self) -> f64 {
        self.def().base_factor
    }

    const fn def(&self) -> &UnitDef {
        match self {
            Unit::Angular(d) | Unit::Linear(d) | Unit::Scale(d) | Unit::Time(d) => d,
        }
    }
}

/// The shared validator, one `const fn` for the runtime constructors and
/// the compile-time twins, so the two paths cannot drift.
fn validated(
    id: ObjectId,
    base_factor: f64,
    field: &'static str,
) -> Result<UnitDef, ConstructionError> {
    match check_factor(base_factor, field) {
        Ok(()) => Ok(UnitDef { id, base_factor }),
        Err(error) => Err(error),
    }
}

/// The shared factor validator; one `const fn` for both construction
/// paths, so they cannot drift. It carries no identity (the identity
/// needs no validation here), so its `Result` is destructor-free and
/// matchable in `const` evaluation.
const fn check_factor(base_factor: f64, field: &'static str) -> Result<(), ConstructionError> {
    if !base_factor.is_finite() {
        return Err(ConstructionError::NonFiniteValue { field });
    }
    if base_factor <= 0.0 {
        return Err(ConstructionError::NonPositiveValue { field });
    }
    Ok(())
}
