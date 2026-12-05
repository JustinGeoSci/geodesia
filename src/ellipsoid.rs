// src/ellipsoid.rs

//! Reference ellipsoids.
//!
//! The canonical representation is the semi-major axis `a` (meters) plus
//! the flattening `f`, with `f = 0` the sphere, a finite and ordinary
//! value, so every formula that consumes eccentricity has one code path
//! and no infinity ever enters the type. Published definitions usually
//! state the *inverse* flattening `1/f` or the semi-minor axis `b`; dedicated
//! constructors accept those forms and convert once, at construction, with
//! the conversion and its rounding documented on each constructor.

use crate::authority::ObjectId;
use crate::error::ConstructionError;

/// A reference ellipsoid, with identity, semi-major axis (meters), and
/// flattening.
///
/// Construct with [`Ellipsoid::from_flattening`],
/// [`Ellipsoid::from_inverse_flattening`], [`Ellipsoid::from_semi_minor`],
/// or [`Ellipsoid::sphere`]. There is no equality operator; compare
/// identities with [`ObjectId`] equality and values through the accessors,
/// stating which comparison you mean.
#[derive(Clone, Debug)]
pub struct Ellipsoid {
    id: ObjectId,
    semi_major_m: f64,
    flattening: f64,
}

impl Ellipsoid {
    /// Builds an ellipsoid from the canonical form, the semi-major axis in
    /// meters and flattening `f`, with `0 <= f < 1` (`f = 0` is the
    /// sphere). No conversion is performed, and the values are stored as
    /// given.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when either value is NaN or
    ///   infinite.
    /// - [`ConstructionError::NonPositiveValue`] when the semi-major axis
    ///   is not strictly positive, or the flattening lies outside
    ///   `0 <= f < 1` (the `field` text names the violated bound).
    pub fn from_flattening(
        id: ObjectId,
        semi_major_m: f64,
        flattening: f64,
    ) -> Result<Self, ConstructionError> {
        validate_semi_major(semi_major_m)?;
        if !flattening.is_finite() {
            return Err(ConstructionError::NonFiniteValue {
                field: "flattening",
            });
        }
        if flattening < 0.0 {
            return Err(ConstructionError::NonPositiveValue {
                field: "flattening (0 <= f < 1 required; f < 0 given)",
            });
        }
        if flattening >= 1.0 {
            return Err(ConstructionError::NonPositiveValue {
                field: "one minus flattening (0 <= f < 1 required; f >= 1 given)",
            });
        }
        Ok(Self {
            id,
            semi_major_m,
            flattening,
        })
    }

    /// Builds an ellipsoid from semi-major axis (meters) and inverse
    /// flattening `1/f`, the form most published definitions state.
    ///
    /// The single conversion is the division `f = 1 / inverse_flattening`,
    /// performed once here and never repeated; it rounds at most once
    /// (<= 0.5 ulp). An infinite `1/f` is rejected rather than treated as
    /// a sphere; [`Ellipsoid::sphere`] states that intent and stores the
    /// ordinary value `f = 0`.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when either value is NaN or
    ///   infinite (including an infinite `1/f`).
    /// - [`ConstructionError::NonPositiveValue`] when the semi-major axis
    ///   is not strictly positive, or `1/f <= 1` (which would mean
    ///   `f >= 1`).
    pub fn from_inverse_flattening(
        id: ObjectId,
        semi_major_m: f64,
        inverse_flattening: f64,
    ) -> Result<Self, ConstructionError> {
        validate_semi_major(semi_major_m)?;
        if !inverse_flattening.is_finite() {
            return Err(ConstructionError::NonFiniteValue {
                field: "inverse flattening",
            });
        }
        if inverse_flattening <= 1.0 {
            return Err(ConstructionError::NonPositiveValue {
                field: "inverse flattening minus one (1/f > 1 required)",
            });
        }
        // The one documented division, f = 1 / (1/f), rounding <= 0.5 ulp.
        let flattening = 1.0 / inverse_flattening;
        Ok(Self {
            id,
            semi_major_m,
            flattening,
        })
    }

    /// The compile-time twin of [`Ellipsoid::from_inverse_flattening`]:
    /// the same validation and the same single division, in a `const`
    /// evaluation, panicking on a rule violation so an invalid entry is a
    /// compile error. Reachable only through the catalog's
    /// `catalog_entry!` confinement. The equivalence tests assert the
    /// compile-time division returns the runtime division's bits.
    pub(crate) const fn from_inverse_flattening_static(
        id: ObjectId,
        semi_major_m: f64,
        inverse_flattening: f64,
    ) -> Self {
        assert!(
            validate_semi_major(semi_major_m).is_ok(),
            "invalid core catalog entry: Ellipsoid"
        );
        assert!(
            inverse_flattening.is_finite() && inverse_flattening > 1.0,
            "invalid core catalog entry: Ellipsoid"
        );
        // The one documented division, evaluated at compile time with the
        // same IEEE rounding the runtime path uses.
        let flattening = 1.0 / inverse_flattening;
        Self {
            id,
            semi_major_m,
            flattening,
        }
    }

    /// Builds an ellipsoid from semi-major and semi-minor axes (meters).
    ///
    /// The conversion is `f = (a - b) / a`, performed once here. It is one
    /// subtraction, exact by Sterbenz's lemma whenever `b >= a/2` (which every
    /// real ellipsoid satisfies), and one division (<= 0.5 ulp). `b = a` yields
    /// the sphere, `f = 0`, as an ordinary value.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when either value is NaN or
    ///   infinite.
    /// - [`ConstructionError::NonPositiveValue`] when either axis is not
    ///   strictly positive, or `b > a` (the semi-minor axis may not exceed
    ///   the semi-major axis).
    pub fn from_semi_minor(
        id: ObjectId,
        semi_major_m: f64,
        semi_minor_m: f64,
    ) -> Result<Self, ConstructionError> {
        validate_semi_major(semi_major_m)?;
        if !semi_minor_m.is_finite() {
            return Err(ConstructionError::NonFiniteValue {
                field: "semi-minor axis",
            });
        }
        if semi_minor_m <= 0.0 {
            return Err(ConstructionError::NonPositiveValue {
                field: "semi-minor axis",
            });
        }
        if semi_minor_m > semi_major_m {
            return Err(ConstructionError::NonPositiveValue {
                field: "semi-major minus semi-minor axis (b <= a required)",
            });
        }
        // The documented conversion f = (a - b) / a. The subtraction is
        // exact for b >= a/2 (Sterbenz), and the division rounds <= 0.5
        // ulp.
        let flattening = (semi_major_m - semi_minor_m) / semi_major_m;
        Ok(Self {
            id,
            semi_major_m,
            flattening,
        })
    }

    /// Builds a sphere of the given radius, with flattening exactly
    /// `0`.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when the radius is NaN or
    ///   infinite.
    /// - [`ConstructionError::NonPositiveValue`] when the radius is not
    ///   strictly positive.
    pub fn sphere(id: ObjectId, radius_m: f64) -> Result<Self, ConstructionError> {
        validate_semi_major(radius_m)?;
        Ok(Self {
            id,
            semi_major_m: radius_m,
            flattening: 0.0,
        })
    }

    /// The compile-time twin of [`Ellipsoid::sphere`]; see
    /// [`Ellipsoid::from_inverse_flattening_static`].
    pub(crate) const fn sphere_static(id: ObjectId, radius_m: f64) -> Self {
        assert!(
            validate_semi_major(radius_m).is_ok(),
            "invalid core catalog entry: Ellipsoid"
        );
        Self {
            id,
            semi_major_m: radius_m,
            flattening: 0.0,
        }
    }

    /// The ellipsoid's identity.
    #[must_use]
    pub const fn id(&self) -> &ObjectId {
        &self.id
    }

    /// Semi-major axis in meters. Finite, strictly positive.
    #[must_use]
    pub fn semi_major_m(&self) -> f64 {
        self.semi_major_m
    }

    /// Flattening `f`, in `0 <= f < 1`; `0` exactly for a sphere.
    #[must_use]
    pub fn flattening(&self) -> f64 {
        self.flattening
    }

    /// Semi-minor axis in meters, derived as `b = a * (1 - f)`.
    ///
    /// The derivation rounds twice, once in `1 - f` and once in the
    /// multiplication, so its relative error from the exact `b` for the
    /// stored `a` and `f` is at most about 2^-52.
    /// For a sphere this returns exactly the radius.
    #[must_use]
    pub fn semi_minor_m(&self) -> f64 {
        self.semi_major_m * (1.0 - self.flattening)
    }

    /// Inverse flattening `1/f`, or `None` for a sphere.
    ///
    /// `None`, not infinity, is the sphere's answer, so no non-finite value
    /// leaves the type. When `Some`, the single division rounds at most
    /// once, so an ellipsoid built by [`Ellipsoid::from_inverse_flattening`]
    /// returns a value within 1 ulp of the one it was built from (and in
    /// practice usually the identical bits, since round-tripping
    /// `1/(1/x)` is exact for many published values).
    #[must_use]
    pub fn inverse_flattening(&self) -> Option<f64> {
        if self.flattening == 0.0 {
            None
        } else {
            Some(1.0 / self.flattening)
        }
    }

    /// Whether this ellipsoid is a sphere (`f == 0`).
    #[must_use]
    pub fn is_sphere(&self) -> bool {
        self.flattening == 0.0
    }
}

/// The shared validator, one `const fn` for the runtime constructors and
/// the compile-time twins, so the two paths cannot drift.
const fn validate_semi_major(semi_major_m: f64) -> Result<(), ConstructionError> {
    if !semi_major_m.is_finite() {
        return Err(ConstructionError::NonFiniteValue {
            field: "semi-major axis",
        });
    }
    if semi_major_m <= 0.0 {
        return Err(ConstructionError::NonPositiveValue {
            field: "semi-major axis",
        });
    }
    Ok(())
}
