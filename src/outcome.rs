// src/outcome.rs

//! The transform-time outcome vocabulary.
//!
//! Every transformed point lands in exactly one of three states, and the
//! vocabulary confronts the caller with all three:
//!
//! - [`PointOutcome::Transformed`]: computed and fully characterized;
//! - [`PointOutcome::Degraded`]: computed, with the characterization
//!   explicitly withdrawn for the stated reasons (the flags, non-empty by
//!   construction);
//! - [`PointOutcome::Failed`]: refused, with a typed reason.
//!
//! `Result` has the wrong arity for this vocabulary, so there is no lossy
//! conversion to one. The accessors are named, honest projections, and
//! none of them erases the degraded state.
//!
//! Batches never abort on a point. A point failure is information about
//! that point, not about the batch. [`BatchError`] exists only for what is
//! wrong before any point is touched (arity mismatch). This module is one
//! of three failure vocabularies, by failure moment, namely value construction
//! ([`crate::error::ConstructionError`]), pipeline construction
//! ([`crate::method::PipelineConstructionError`]), and transform time
//! (here). None borrows another's variants.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::authority::ObjectId;
use crate::pipeline::TransformOptions;
use crate::point::CoordKind;

// ===========================================================================
// Degraded flags
// ===========================================================================

/// One reason a computed point's characterization is withdrawn.
///
/// Non-exhaustive: further reasons (grid extrapolation, say) are added as flag
/// variants, not as new outcome states. Treat an unrecognized variant as a
/// reason you do not understand but must still surface. The point stays
/// degraded.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[non_exhaustive]
pub enum DegradedFlag {
    /// The point lies outside a step's stated area of use; the result is
    /// computed but its accuracy is uncharacterized there.
    OutsideAreaOfUse,
}

impl fmt::Display for DegradedFlag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DegradedFlag::OutsideAreaOfUse => f.write_str("outside area of use"),
        }
    }
}

/// The non-empty set of reasons a point is degraded.
///
/// Non-empty by construction, because a degraded point without a reason
/// would be an uncharacterized result wearing a label, which this crate
/// refuses to represent.
#[derive(Clone, PartialEq, Debug)]
pub struct DegradedFlags {
    flags: Vec<DegradedFlag>,
}

impl DegradedFlags {
    /// Builds the set from its first reason; a set cannot exist empty.
    pub(crate) fn new(first: DegradedFlag) -> Self {
        Self { flags: vec![first] }
    }

    /// Adds a reason; duplicates are kept out (the set is a set).
    pub(crate) fn insert(&mut self, flag: DegradedFlag) {
        if !self.flags.contains(&flag) {
            self.flags.push(flag);
        }
    }

    /// Whether the set carries this reason.
    #[must_use]
    pub fn contains(&self, flag: DegradedFlag) -> bool {
        self.flags.contains(&flag)
    }

    /// The reasons, in first-raised order.
    pub fn iter(&self) -> impl Iterator<Item = DegradedFlag> + '_ {
        self.flags.iter().copied()
    }

    /// The number of distinct reasons (at least 1).
    #[must_use]
    pub fn len(&self) -> usize {
        self.flags.len()
    }

    /// Always `false`, since the set is non-empty by construction.
    /// Provided so the type does not look like it might be empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        false
    }
}

impl fmt::Display for DegradedFlags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, flag) in self.flags.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            write!(f, "{flag}")?;
        }
        Ok(())
    }
}

// ===========================================================================
// TransformError
// ===========================================================================

/// A per-point refusal, with its reason.
///
/// Non-exhaustive: variants may be added. Treat an unrecognized variant as a
/// refusal you cannot interpret further. The point still has no result.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum TransformError {
    /// An input component was NaN or infinite; the engine refuses
    /// non-finite coordinates at its door.
    NonFiniteInput {
        /// Index of the offending component in the input tuple.
        axis: usize,
    },
    /// A step computed a value outside f64's representable range (infinity
    /// or NaN). Distinct from a method-domain error, which is knowable
    /// before computing; this is the number format's range, discoverable
    /// only after. Raised by the pipeline executor's finiteness invariant,
    /// never bypassed by any method, option, or mode.
    NonFiniteResult {
        /// Index of the offending component in that step's output tuple.
        axis: usize,
        /// Position of the step in the pipeline, 0-based.
        step_index: usize,
        /// The method identity of the step that produced it.
        method: ObjectId,
    },
    /// The point was degraded and the call ran in strict mode, which
    /// upgrades degradation to refusal. The flags are the same ones the
    /// lenient call would have carried.
    DegradedInStrictMode {
        /// The degradation reasons.
        flags: DegradedFlags,
    },
    /// The point lies outside a method's published domain. Knowable
    /// before computing and stated with the published boundary, as
    /// distinct from [`TransformError::NonFiniteResult`], which guards the
    /// number format after computing.
    OutOfDomain {
        /// The method identity of the refusing step.
        method: ObjectId,
        /// The published domain boundary the point falls outside.
        detail: &'static str,
    },
    /// The point's defining quantity lies beyond the range over which
    /// the method's result is characterized. The input is valid and the
    /// method is mathematically defined there. What is missing is a
    /// demonstrated accuracy, and an uncharacterized result is never
    /// returned as though it had one. Always a refusal, in every mode,
    /// and no option relaxes it.
    OutsideCharacterizedRange {
        /// Position of the refusing step in the pipeline, 0-based.
        step_index: usize,
        /// The refusing method's identity.
        method: &'static str,
        /// The bounded quantity, by name (for the Transverse Mercator
        /// band, the distance from the central meridian, in meters).
        quantity: &'static str,
        /// The value the point presented, in the quantity's units.
        value: f64,
        /// The largest characterized value, in the same units.
        maximum: f64,
    },
}

impl fmt::Display for TransformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransformError::NonFiniteInput { axis } => {
                write!(f, "non-finite input component on axis {axis}")
            }
            TransformError::NonFiniteResult {
                axis,
                step_index,
                method,
            } => write!(
                f,
                "step {step_index} ({method}) computed a value outside f64 range on axis {axis}"
            ),
            TransformError::DegradedInStrictMode { flags } => {
                write!(f, "degraded in strict mode: {flags}")
            }
            TransformError::OutOfDomain { method, detail } => {
                write!(f, "outside the domain of {method}: {detail}")
            }
            // The range-refusal wording, byte for byte the one the
            // construction-time refusal renders; the step index is a
            // structured field, never part of the rendering.
            TransformError::OutsideCharacterizedRange {
                step_index: _,
                method,
                quantity,
                value,
                maximum,
            } => write!(
                f,
                "outside the characterized range of {method}: {quantity} {value} exceeds \
                 {maximum}; the defining series' truncation is characterized only up to that \
                 value"
            ),
        }
    }
}

impl core::error::Error for TransformError {}

// ===========================================================================
// PointOutcome
// ===========================================================================

/// The outcome of transforming one point, which is computed and
/// characterized, computed but explicitly degraded, or refused.
///
/// `#[must_use]`, because dropping an outcome drops a per-point
/// verdict. Non-exhaustive: more states would be new verdicts. Treat an
/// unrecognized variant as **not** a characterized success.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
#[must_use]
pub enum PointOutcome<P: CoordKind> {
    /// Computed, fully characterized.
    Transformed(P),
    /// Computed, with the characterization withdrawn for the stated
    /// reasons. The coordinate is real output; its accuracy is not vouched
    /// for.
    Degraded {
        /// The computed coordinate.
        point: P,
        /// Why the characterization is withdrawn (non-empty).
        flags: DegradedFlags,
    },
    /// Refused, with a typed reason. No coordinate exists.
    Failed(TransformError),
}

impl<P: CoordKind> PointOutcome<P> {
    /// The point, only when fully characterized. A degraded point is not
    /// returned here, since this projection never erases the degraded
    /// state.
    #[must_use]
    pub fn transformed(&self) -> Option<P> {
        match self {
            PointOutcome::Transformed(point) => Some(*point),
            _ => None,
        }
    }

    /// The computed point together with its degradation reasons, only when
    /// degraded.
    #[must_use]
    pub fn degraded(&self) -> Option<(P, &DegradedFlags)> {
        match self {
            PointOutcome::Degraded { point, flags } => Some((*point, flags)),
            _ => None,
        }
    }

    /// The refusal, only when failed.
    #[must_use]
    pub fn failure(&self) -> Option<&TransformError> {
        match self {
            PointOutcome::Failed(error) => Some(error),
            _ => None,
        }
    }
}

// ===========================================================================
// Batch results
// ===========================================================================

/// Counts of each outcome kind in a batch. `total` always equals the
/// number of input points, because batches never abort on a point.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BatchSummary {
    total: usize,
    transformed: usize,
    degraded: usize,
    failed: usize,
}

impl BatchSummary {
    pub(crate) fn count<P: CoordKind>(outcomes: &[PointOutcome<P>]) -> Self {
        let mut summary = Self {
            total: outcomes.len(),
            transformed: 0,
            degraded: 0,
            failed: 0,
        };
        for outcome in outcomes {
            match outcome {
                PointOutcome::Transformed(_) => summary.transformed += 1,
                PointOutcome::Degraded { .. } => summary.degraded += 1,
                PointOutcome::Failed(_) => summary.failed += 1,
            }
        }
        summary
    }

    /// Number of input points.
    #[must_use]
    pub fn total(&self) -> usize {
        self.total
    }

    /// Number of fully characterized results.
    #[must_use]
    pub fn transformed(&self) -> usize {
        self.transformed
    }

    /// Number of computed-but-degraded results.
    #[must_use]
    pub fn degraded(&self) -> usize {
        self.degraded
    }

    /// Number of refused points.
    #[must_use]
    pub fn failed(&self) -> usize {
        self.failed
    }
}

/// The result of one batch call. It holds the per-point outcomes in
/// input order, the outcome counts, and an echo of the options the
/// batch ran under, so a result can always say which posture produced
/// it.
#[derive(Clone, Debug)]
pub struct BatchResult<P: CoordKind> {
    outcomes: Vec<PointOutcome<P>>,
    summary: BatchSummary,
    options: TransformOptions,
}

impl<P: CoordKind> BatchResult<P> {
    pub(crate) fn new(outcomes: Vec<PointOutcome<P>>, options: TransformOptions) -> Self {
        let summary = BatchSummary::count(&outcomes);
        Self {
            outcomes,
            summary,
            options,
        }
    }

    /// The per-point outcomes, in input order.
    pub fn outcomes(&self) -> &[PointOutcome<P>] {
        &self.outcomes
    }

    /// The outcomes, by value, in input order.
    #[must_use = "the outcomes carry every per-point verdict"]
    pub fn into_outcomes(self) -> Vec<PointOutcome<P>> {
        self.outcomes
    }

    /// The outcome counts.
    #[must_use]
    pub fn summary(&self) -> &BatchSummary {
        &self.summary
    }

    /// The options this batch ran under.
    #[must_use]
    pub fn options(&self) -> &TransformOptions {
        &self.options
    }
}

/// A batch-level error, something wrong before any point is touched.
///
/// Non-exhaustive. Treat an unrecognized variant as a batch that produced
/// nothing.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum BatchError {
    /// The point arity does not match the pipeline's interfaces (a 2D
    /// slice into a 3D pipeline, say).
    ArityMismatch {
        /// The dimension the pipeline's interfaces carry.
        pipeline_dimension: usize,
        /// The dimension of the points offered.
        point_dimension: usize,
    },
    /// The strict posture refuses a pipeline whose frame flow allowed an
    /// ensemble endpoint. Under strict options an uncharacterizable frame
    /// ambiguity is an error, not a priced convenience.
    StrictEnsembleEndpoint {
        /// Which endpoint names the ensemble.
        end: crate::method::PipelineEnd,
        /// The ensemble's identity.
        ensemble: ObjectId,
        /// The registry-stated spread, in meters.
        spread_m: f64,
    },
}

impl fmt::Display for BatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BatchError::ArityMismatch {
                pipeline_dimension,
                point_dimension,
            } => write!(
                f,
                "arity mismatch: the pipeline carries {pipeline_dimension}-dimensional interfaces, the points are {point_dimension}-dimensional"
            ),
            // The strict-mode ensemble refusal (P7), byte-asserted by the
            // frame-pair tests.
            BatchError::StrictEnsembleEndpoint {
                end,
                ensemble,
                spread_m,
            } => write!(
                f,
                "strict mode: {end} endpoint references datum ensemble {ensemble} (spread \
                 {spread_m} m); ensemble membership of the declared frame pair is not verifiable \
                 without catalog data"
            ),
        }
    }
}

impl core::error::Error for BatchError {}
