// src/error.rs

//! Construction-time errors and the datum-ambiguity report.
//!
//! Every failure in this crate is a typed value with a reason. NaN and
//! infinity are never used as signals, and nothing fails silently. The
//! error enum is non-exhaustive, so variants may be added.
//!
//! [`AmbiguityReport`] belongs to the crate's explanation vocabulary. It is
//! structured data with a human-readable rendering, produced when a pair of
//! CRSs cannot name a characterized relationship because a datum ensemble is
//! involved and no member realization was chosen.

use core::fmt;

use crate::authority::ObjectId;
use crate::axis::AxisDirection;
use crate::crs::Crs;
use crate::datum::EnsembleInfo;
use crate::unit::UnitKind;

// ===========================================================================
// ConstructionError
// ===========================================================================

/// A value failed construction-time validation.
///
/// Non-exhaustive: variants may be added. Treat an unrecognized variant
/// as a failure you cannot interpret further. It is still a failure.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum ConstructionError {
    /// A numeric field was NaN or infinite. Non-finite values never enter
    /// a core type.
    NonFiniteValue {
        /// The field that was non-finite.
        field: &'static str,
    },
    /// A numeric field lay outside its required positive domain, zero or
    /// negative where strict positivity is required, or outside a stated
    /// bound (the field text names the bound in that case).
    NonPositiveValue {
        /// The field (with its violated bound, where one applies).
        field: &'static str,
    },
    /// A coordinate system was given the wrong number of axes.
    AxisArity {
        /// Minimum number of axes accepted.
        expected_min: usize,
        /// Maximum number of axes accepted.
        expected_max: usize,
        /// Number of axes given.
        got: usize,
    },
    /// A unit's kind does not fit where it was used (a linear unit on a
    /// latitude axis, say).
    UnitKindMismatch {
        /// Where the mismatch occurred.
        field: &'static str,
        /// The axis index, when the mismatch is on a coordinate system
        /// axis.
        axis: Option<usize>,
        /// The unit kind required there.
        expected: UnitKind,
    },
    /// Two axes of one coordinate system share a direction.
    DuplicateAxisDirection {
        /// The repeated direction.
        direction: AxisDirection,
    },
    /// A text field failed validation.
    InvalidText {
        /// The field that was invalid.
        field: &'static str,
        /// Why it was rejected.
        reason: &'static str,
    },
}

impl fmt::Display for ConstructionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConstructionError::NonFiniteValue { field } => {
                write!(f, "non-finite value for {field}")
            }
            ConstructionError::NonPositiveValue { field } => {
                write!(f, "value outside its positive domain for {field}")
            }
            ConstructionError::AxisArity {
                expected_min,
                expected_max,
                got,
            } => write!(
                f,
                "coordinate system needs between {expected_min} and {expected_max} axes, got {got}"
            ),
            ConstructionError::UnitKindMismatch {
                field,
                axis,
                expected,
            } => match axis {
                Some(index) => write!(
                    f,
                    "unit kind mismatch for {field} (axis {index}): {expected} unit required"
                ),
                None => write!(
                    f,
                    "unit kind mismatch for {field}: {expected} unit required"
                ),
            },
            ConstructionError::DuplicateAxisDirection { direction } => {
                write!(f, "duplicate axis direction {direction:?}")
            }
            ConstructionError::InvalidText { field, reason } => {
                write!(f, "invalid text for {field}: {reason}")
            }
        }
    }
}

impl core::error::Error for ConstructionError {}

// ===========================================================================
// AmbiguityReport
// ===========================================================================

/// A structured report that a CRS pair's datum relationship is ambiguous.
/// The identities differ and at least one side is a datum ensemble whose
/// member realization was not chosen.
///
/// The report is data first, every fact readable through an accessor, and
/// its [`fmt::Display`] renders the human-readable message from those
/// facts alone. It is produced by [`describe_datum_ambiguity`].
#[derive(Clone, Debug)]
pub struct AmbiguityReport {
    source_crs: ObjectId,
    target_crs: ObjectId,
    source_datum: ObjectId,
    target_datum: ObjectId,
    source_ensemble_accuracy_m: Option<f64>,
    target_ensemble_accuracy_m: Option<f64>,
}

impl AmbiguityReport {
    /// Identity of the source CRS.
    #[must_use]
    pub fn source_crs(&self) -> &ObjectId {
        &self.source_crs
    }

    /// Identity of the target CRS.
    #[must_use]
    pub fn target_crs(&self) -> &ObjectId {
        &self.target_crs
    }

    /// Identity of the source CRS's datum.
    #[must_use]
    pub fn source_datum(&self) -> &ObjectId {
        &self.source_datum
    }

    /// Identity of the target CRS's datum.
    #[must_use]
    pub fn target_datum(&self) -> &ObjectId {
        &self.target_datum
    }

    /// Ensemble accuracy of the source datum in meters, when the source is
    /// an ensemble.
    #[must_use]
    pub fn source_ensemble_accuracy_m(&self) -> Option<f64> {
        self.source_ensemble_accuracy_m
    }

    /// Ensemble accuracy of the target datum in meters, when the target is
    /// an ensemble.
    #[must_use]
    pub fn target_ensemble_accuracy_m(&self) -> Option<f64> {
        self.target_ensemble_accuracy_m
    }
}

fn write_side(
    f: &mut fmt::Formatter<'_>,
    role: &str,
    datum: &ObjectId,
    ensemble_accuracy_m: Option<f64>,
) -> fmt::Result {
    match ensemble_accuracy_m {
        Some(accuracy_m) => writeln!(
            f,
            "  {role} datum {datum} is a datum ensemble (ensemble accuracy {accuracy_m} m); no member realization was given"
        ),
        None => writeln!(
            f,
            "  {role} datum {datum} identifies a single reference frame"
        ),
    }
}

impl fmt::Display for AmbiguityReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "datum ambiguity: a transformation from {} to {} cannot be characterized without a realization choice",
            self.source_crs, self.target_crs
        )?;
        write_side(
            f,
            "source",
            &self.source_datum,
            self.source_ensemble_accuracy_m,
        )?;
        write_side(
            f,
            "target",
            &self.target_datum,
            self.target_ensemble_accuracy_m,
        )?;
        write!(
            f,
            "  ensemble member realizations are not identified by the loaded catalog; choose a coordinate reference system bound to an explicit realization to obtain a characterized transformation"
        )
    }
}

/// Reports whether transforming between two CRSs would be ambiguous at the
/// datum level, meaning their datum identities differ and at least one
/// side is a datum ensemble with no member realization chosen.
///
/// Returns `None` when the datums share one identity (the same entity,
/// ensemble or not, leaves nothing to disambiguate), and when both sides
/// are single realizations (two definite frames are a
/// transformation-selection question, not an identity ambiguity). The
/// report is built from in-type data alone and does not consult any
/// catalog.
#[must_use]
pub fn describe_datum_ambiguity(source: &Crs, target: &Crs) -> Option<AmbiguityReport> {
    let source_datum = source.datum();
    let target_datum = target.datum();
    if source_datum.id() == target_datum.id() {
        return None;
    }
    let source_acc = source_datum.ensemble().map(EnsembleInfo::accuracy_m);
    let target_acc = target_datum.ensemble().map(EnsembleInfo::accuracy_m);
    if source_acc.is_none() && target_acc.is_none() {
        return None;
    }
    Some(AmbiguityReport {
        source_crs: source.id().clone(),
        target_crs: target.id().clone(),
        source_datum: source_datum.id().clone(),
        target_datum: target_datum.id().clone(),
        source_ensemble_accuracy_m: source_acc,
        target_ensemble_accuracy_m: target_acc,
    })
}
