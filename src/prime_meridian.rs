// src/prime_meridian.rs

//! Prime meridians.
//!
//! The prime meridian is always stored, never defaulted. Treating a
//! Paris-referenced longitude as Greenwich-referenced is approximately 2°20′
//! of silent error, which is exactly the class of failure this crate's types
//! exist to make impossible. The offset from Greenwich is stored as the
//! authority publishes it, a value with its angular unit, so a
//! grad-published meridian (Paris) is not silently reinterpreted as
//! degrees.

use crate::authority::ObjectId;
use crate::error::ConstructionError;
use crate::unit::{Unit, UnitKind};

/// A prime meridian, its identity plus the longitude of this meridian
/// measured from Greenwich, in an explicit angular unit.
#[derive(Clone, Debug)]
pub struct PrimeMeridian {
    id: ObjectId,
    greenwich_longitude: f64,
    unit: Unit,
}

impl PrimeMeridian {
    /// Builds a prime meridian from its Greenwich longitude and the
    /// angular unit that longitude is expressed in.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when the longitude is NaN
    ///   or infinite.
    /// - [`ConstructionError::UnitKindMismatch`] when the unit is not an
    ///   angular unit.
    pub fn new(
        id: ObjectId,
        greenwich_longitude: f64,
        unit: Unit,
    ) -> Result<Self, ConstructionError> {
        match validate_prime_meridian(greenwich_longitude, &unit) {
            Ok(()) => Ok(Self {
                id,
                greenwich_longitude,
                unit,
            }),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`PrimeMeridian::new`]: the same
    /// validator, panicking on a rule violation so that, inside a `const`
    /// evaluation, an invalid entry is a compile error. Reachable only
    /// through the catalog's `catalog_entry!` confinement.
    pub(crate) const fn new_static(id: ObjectId, greenwich_longitude: f64, unit: Unit) -> Self {
        match validate_prime_meridian(greenwich_longitude, &unit) {
            Ok(()) => Self {
                id,
                greenwich_longitude,
                unit,
            },
            Err(_) => panic!("invalid core catalog entry: PrimeMeridian"),
        }
    }

    /// The prime meridian's identity.
    #[must_use]
    pub const fn id(&self) -> &ObjectId {
        &self.id
    }

    /// Longitude of this meridian from Greenwich, in [`Self::unit`].
    /// Stored exactly as published; no unit conversion is performed.
    #[must_use]
    pub fn greenwich_longitude(&self) -> f64 {
        self.greenwich_longitude
    }

    /// The angular unit of [`Self::greenwich_longitude`].
    #[must_use]
    pub fn unit(&self) -> &Unit {
        &self.unit
    }
}

// ===========================================================================
// Shared validation
// ===========================================================================

/// The shared validator, one `const fn` for the runtime constructor and
/// the compile-time twin, so the two paths cannot drift. The unit-kind
/// rule compares through `matches!` because derived `==` is not callable
/// in `const fn`.
const fn validate_prime_meridian(
    greenwich_longitude: f64,
    unit: &Unit,
) -> Result<(), ConstructionError> {
    if !greenwich_longitude.is_finite() {
        return Err(ConstructionError::NonFiniteValue {
            field: "prime meridian Greenwich longitude",
        });
    }
    if !matches!(unit.kind(), UnitKind::Angular) {
        return Err(ConstructionError::UnitKindMismatch {
            field: "prime meridian Greenwich longitude unit",
            axis: None,
            expected: UnitKind::Angular,
        });
    }
    Ok(())
}
