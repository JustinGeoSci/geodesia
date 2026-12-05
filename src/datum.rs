// src/datum.rs

//! Geodetic datums (reference frames).
//!
//! Frame identity is flat. Each datum is an authority-qualified identity,
//! and relationships between frames (ensemble membership, realization
//! sequences, supersession) are catalog data, not type structure. The
//! registry publishes relationships as data, and data can be corrected
//! release over release, which a taxonomy baked into the type could not
//! be.
//!
//! Two facts ride in the type because their absence would permit silently
//! wrong answers:
//!
//! - the ensemble marker with its ensemble accuracy. A member of a datum
//!   ensemble is never picked silently, so the fact that an identity
//!   names an ensemble, and how far apart its members may be, rides
//!   wherever the datum value goes;
//! - the optional frame reference epoch of a dynamic frame, distinct from
//!   any coordinate observation epoch, which is a property of data, not of
//!   the frame, and has no slot here.

use crate::authority::ObjectId;
use crate::ellipsoid::Ellipsoid;
use crate::error::ConstructionError;
use crate::prime_meridian::PrimeMeridian;

// ===========================================================================
// Epoch
// ===========================================================================

/// A frame reference epoch, as a decimal year (`2024.0`, say).
///
/// This is the epoch at which a dynamic reference frame's defining
/// coordinates are stated. It is not a coordinate observation epoch, and
/// the two are never conflated. Nothing in this crate supplies a default
/// epoch, so an operation that needs an epoch it does not have is a
/// typed error, never a guess.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Epoch(f64);

impl Epoch {
    /// Builds an epoch from a decimal year.
    ///
    /// # Errors
    ///
    /// Returns [`ConstructionError::NonFiniteValue`] when the year is NaN
    /// or infinite.
    pub fn new(decimal_year: f64) -> Result<Self, ConstructionError> {
        match validate_epoch(decimal_year) {
            Ok(()) => Ok(Self(decimal_year)),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`Epoch::new`]: the same validator,
    /// panicking on a rule violation so that, inside a `const`
    /// evaluation, an invalid entry is a compile error. Reachable only
    /// through the catalog's `catalog_entry!` confinement.
    pub(crate) const fn new_static(decimal_year: f64) -> Self {
        match validate_epoch(decimal_year) {
            Ok(()) => Self(decimal_year),
            Err(_) => panic!("invalid core catalog entry: Epoch"),
        }
    }

    /// The epoch as a decimal year.
    #[must_use]
    pub fn value(self) -> f64 {
        self.0
    }
}

// ===========================================================================
// EnsembleInfo
// ===========================================================================

/// The ensemble marker. This identity names a datum ensemble, whose
/// members differ by up to the stated accuracy.
#[derive(Clone, PartialEq, Debug)]
pub struct EnsembleInfo {
    accuracy_m: f64,
}

impl EnsembleInfo {
    /// Builds an ensemble marker from the ensemble accuracy in meters,
    /// the authority's statement of how far apart ensemble members may be.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when the accuracy is NaN or
    ///   infinite.
    /// - [`ConstructionError::NonPositiveValue`] when the accuracy is not
    ///   strictly positive.
    pub fn new(accuracy_m: f64) -> Result<Self, ConstructionError> {
        match validate_ensemble_accuracy(accuracy_m) {
            Ok(()) => Ok(Self { accuracy_m }),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`EnsembleInfo::new`]; see
    /// [`Epoch::new_static`].
    pub(crate) const fn new_static(accuracy_m: f64) -> Self {
        match validate_ensemble_accuracy(accuracy_m) {
            Ok(()) => Self { accuracy_m },
            Err(_) => panic!("invalid core catalog entry: EnsembleInfo"),
        }
    }

    /// Ensemble accuracy in meters. Finite, strictly positive.
    #[must_use]
    pub fn accuracy_m(&self) -> f64 {
        self.accuracy_m
    }
}

// ===========================================================================
// EnsembleStatus
// ===========================================================================

/// Whether a datum identity names a single realization or an ensemble.
///
/// Non-exhaustive: more vocabulary may be added. Treat an unrecognized
/// variant as not known to be a single realization, like an ensemble of
/// unknown accuracy, never as a single frame.
#[derive(Clone, Copy, PartialEq, Debug)]
#[non_exhaustive]
pub enum EnsembleStatus {
    /// The identity names one specific reference frame realization.
    SingleRealization,
    /// The identity names a datum ensemble whose members differ by up to
    /// `accuracy_m` meters.
    Ensemble {
        /// Ensemble accuracy in meters.
        accuracy_m: f64,
    },
}

// ===========================================================================
// DatumSameness
// ===========================================================================

/// The answer to the named comparison "do these two datums identify the
/// same reference frame?" ([`GeodeticDatum::same_frame_identity`]).
///
/// Non-exhaustive: richer vocabulary may be added (different identities
/// within one ensemble, say). Treat an unrecognized variant as not known
/// to be the same frame, refusal-shaped and never acceptance-shaped.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum DatumSameness {
    /// The identities are equal, naming the same catalog entity
    /// (whether that entity is a single realization or an ensemble).
    SameFrame,
    /// The identities differ and both sides are single realizations, so
    /// the frames are definitely different.
    DifferentFrames,
    /// The identities differ and at least one side is a datum ensemble.
    /// This is never reported as plainly different. The ensemble's members
    /// are not identified in the type, so the pair is ambiguous up to the
    /// ensemble accuracy, not known to be distinct.
    EnsembleInvolved {
        /// The largest ensemble accuracy among the sides that are
        /// ensembles, in meters, which is the spread that bounds the
        /// ambiguity.
        ensemble_accuracy_m: f64,
        /// Whether the receiver (source) side is an ensemble.
        source_is_ensemble: bool,
        /// Whether the argument (target) side is an ensemble.
        target_is_ensemble: bool,
    },
}

// ===========================================================================
// GeodeticDatum
// ===========================================================================

/// A geodetic datum, with flat frame identity, ellipsoid and prime
/// meridian by value, the ensemble marker, and the optional frame
/// reference epoch.
///
/// Built through [`GeodeticDatum::new`] and its builder. There is no
/// equality operator; the named comparison is
/// [`GeodeticDatum::same_frame_identity`].
#[derive(Clone, Debug)]
pub struct GeodeticDatum {
    id: ObjectId,
    ellipsoid: Ellipsoid,
    prime_meridian: PrimeMeridian,
    ensemble: Option<EnsembleInfo>,
    frame_epoch: Option<Epoch>,
}

impl GeodeticDatum {
    /// The compile-time form of construction, which assembles the struct
    /// from its parts, each part already validated at its own
    /// construction (the builder's `build` has no checks of its own, so
    /// there is nothing to share or drift from). It is a direct
    /// constructor rather than a `const` builder chain, because stable
    /// `const` evaluation cannot consume a value whose type carries
    /// destructor glue, which the builder does through its identity's
    /// text code. Reachable only through the catalog's `catalog_entry!`
    /// confinement.
    ///
    /// # Any future cross-field rule must be shared
    ///
    /// `build` has no check that looks at several fields together, so
    /// today there is nothing to share. If one is ever added, it goes
    /// in a `const fn` validator that both `build` and this constructor
    /// call. Adding it to `build` alone would open a construction path
    /// that skips validation, and no such path may exist.
    pub(crate) const fn new_static(
        id: ObjectId,
        ellipsoid: Ellipsoid,
        prime_meridian: PrimeMeridian,
        ensemble: Option<EnsembleInfo>,
        frame_epoch: Option<Epoch>,
    ) -> Self {
        Self {
            id,
            ellipsoid,
            prime_meridian,
            ensemble,
            frame_epoch,
        }
    }

    /// Starts building a datum from its mandatory parts, the identity,
    /// ellipsoid, and prime meridian (always stated, never defaulted).
    /// Optional parts, the ensemble marker and the frame reference epoch
    /// of a dynamic frame, are builder methods.
    // `new` is the specified entry point of the validated builder path; it
    // deliberately returns the builder, not Self:
    #[allow(clippy::new_ret_no_self)]
    #[must_use]
    pub const fn new(
        id: ObjectId,
        ellipsoid: Ellipsoid,
        prime_meridian: PrimeMeridian,
    ) -> GeodeticDatumBuilder {
        GeodeticDatumBuilder {
            id,
            ellipsoid,
            prime_meridian,
            ensemble: None,
            frame_epoch: None,
        }
    }

    /// The datum's identity.
    #[must_use]
    pub const fn id(&self) -> &ObjectId {
        &self.id
    }

    /// The datum's ellipsoid.
    #[must_use]
    pub fn ellipsoid(&self) -> &Ellipsoid {
        &self.ellipsoid
    }

    /// The datum's prime meridian.
    #[must_use]
    pub fn prime_meridian(&self) -> &PrimeMeridian {
        &self.prime_meridian
    }

    /// The ensemble marker, when this identity names a datum ensemble.
    #[must_use]
    pub fn ensemble(&self) -> Option<&EnsembleInfo> {
        self.ensemble.as_ref()
    }

    /// The frame reference epoch, when this is a dynamic frame.
    #[must_use]
    pub fn frame_epoch(&self) -> Option<Epoch> {
        self.frame_epoch
    }

    /// Whether this identity names a datum ensemble.
    #[must_use]
    pub fn is_ensemble(&self) -> bool {
        self.ensemble.is_some()
    }

    /// Single realization or ensemble, as vocabulary.
    #[must_use]
    pub fn ensemble_status(&self) -> EnsembleStatus {
        match &self.ensemble {
            None => EnsembleStatus::SingleRealization,
            Some(info) => EnsembleStatus::Ensemble {
                accuracy_m: info.accuracy_m(),
            },
        }
    }

    /// Named comparison. Do these two datums identify the same reference
    /// frame?
    ///
    /// This is an identity comparison (equal identities mean the same
    /// catalog entity), made ensemble-aware. When the identities differ
    /// and either side is an ensemble, the answer is
    /// [`DatumSameness::EnsembleInvolved`], never
    /// [`DatumSameness::DifferentFrames`], because the type does not know
    /// the ensemble's members, and plainly different would overclaim. It
    /// does not compare defining values; definitional equivalence is a
    /// separate, catalog-informed question.
    #[must_use]
    pub fn same_frame_identity(&self, target: &GeodeticDatum) -> DatumSameness {
        if self.id == target.id {
            return DatumSameness::SameFrame;
        }
        let source_acc = self.ensemble.as_ref().map(EnsembleInfo::accuracy_m);
        let target_acc = target.ensemble.as_ref().map(EnsembleInfo::accuracy_m);
        match (source_acc, target_acc) {
            (None, None) => DatumSameness::DifferentFrames,
            (s, t) => DatumSameness::EnsembleInvolved {
                // The ambiguity is bounded by the worst spread involved.
                ensemble_accuracy_m: crate::math::exact::fmax(s.unwrap_or(0.0), t.unwrap_or(0.0)),
                source_is_ensemble: s.is_some(),
                target_is_ensemble: t.is_some(),
            },
        }
    }
}

/// Builder for [`GeodeticDatum`]; obtained from [`GeodeticDatum::new`].
#[derive(Clone, Debug)]
pub struct GeodeticDatumBuilder {
    id: ObjectId,
    ellipsoid: Ellipsoid,
    prime_meridian: PrimeMeridian,
    ensemble: Option<EnsembleInfo>,
    frame_epoch: Option<Epoch>,
}

impl GeodeticDatumBuilder {
    /// Marks the datum as a datum ensemble with the given accuracy.
    #[must_use]
    pub const fn ensemble(mut self, info: EnsembleInfo) -> Self {
        self.ensemble = Some(info);
        self
    }

    /// Sets the frame reference epoch of a dynamic frame.
    #[must_use]
    pub const fn frame_epoch(mut self, epoch: Epoch) -> Self {
        self.frame_epoch = Some(epoch);
        self
    }

    /// Finishes construction.
    ///
    /// Every component was validated at its own construction
    /// ([`EnsembleInfo::new`], [`Epoch::new`], the ellipsoid and
    /// prime-meridian constructors), so no value can reach this point
    /// invalid; `build` is fallible by contract so that cross-field
    /// validation can be added without changing any caller.
    ///
    /// # Errors
    ///
    /// No error is produced; see above.
    // Fallible-by-contract (uniform validated construction path), so the
    // always-Ok body is intentional:
    #[allow(clippy::unnecessary_wraps)]
    pub fn build(self) -> Result<GeodeticDatum, ConstructionError> {
        Ok(GeodeticDatum {
            id: self.id,
            ellipsoid: self.ellipsoid,
            prime_meridian: self.prime_meridian,
            ensemble: self.ensemble,
            frame_epoch: self.frame_epoch,
        })
    }
}

// ===========================================================================
// Shared validation
// ===========================================================================

/// The shared validators, one `const fn` each, called by the runtime
/// constructors and the compile-time twins so the two paths cannot drift.
const fn validate_epoch(decimal_year: f64) -> Result<(), ConstructionError> {
    if !decimal_year.is_finite() {
        return Err(ConstructionError::NonFiniteValue {
            field: "epoch decimal year",
        });
    }
    Ok(())
}

const fn validate_ensemble_accuracy(accuracy_m: f64) -> Result<(), ConstructionError> {
    if !accuracy_m.is_finite() {
        return Err(ConstructionError::NonFiniteValue {
            field: "ensemble accuracy",
        });
    }
    if accuracy_m <= 0.0 {
        return Err(ConstructionError::NonPositiveValue {
            field: "ensemble accuracy",
        });
    }
    Ok(())
}
