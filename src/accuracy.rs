// src/accuracy.rs

//! The accuracy vocabulary.
//!
//! An accuracy statement here is two-dimensional. The first dimension is
//! the **definitional status**: a conversion is definitionally exact (the
//! formula is the definition), while a transformation carries a stated
//! accuracy in meters with its source. The second dimension is **method
//! fitness**, structured words rather than a number. Web Mercator, for
//! example, is exact for its own definition yet is not a conformal
//! ellipsoidal projection, and no meters figure expresses that.
//! Implementation agreement lives outside the type, in the versioned
//! tolerance reports.
//!
//! Composition rules, fixed by design:
//!
//! 1. Composition is **conservative summation**: exact contributes zero,
//!    stated accuracies add, and the total is documented as an upper
//!    bound, never a root-sum-square. An explainable pessimism beats an
//!    unexplainable independence assumption.
//! 2. The per-step breakdown is never pre-collapsed. The composed total
//!    and the contribution list travel together.
//! 3. There is no `Unknown`. A step without a statable accuracy cannot be
//!    constructed, so a pipeline either states its accuracy or does not
//!    build.
//!
//! A pipeline of exact steps composes to [`ComposedAccuracy::Exact`],
//! never to "plus or minus zero meters": a perfection claim about an
//! implementation is forbidden here, so the rendering states definitional
//! exactness and points to the tolerance reports for implementation
//! agreement.

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::authority::ObjectId;
use crate::error::ConstructionError;

// ===========================================================================
// Sources and definitional status
// ===========================================================================

/// Where a stated accuracy figure (or a parameter set) came from. A
/// caller-supplied figure composes like any other but is marked in
/// explanations as the caller's claim, never the engine's vouch.
///
/// Non-exhaustive: more sources may be added. Treat an unrecognized variant
/// as a source you cannot interpret; it is still a stated claim, never the
/// engine's vouch.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum AccuracySource {
    /// Stated by a core-catalog entry, identified here.
    CoreCatalog(ObjectId),
    /// Supplied by the caller, composed but never vouched for.
    CallerSupplied,
    /// Stated by a loaded catalog's record, identified here; the catalog
    /// itself is named on the explanation's catalog version line.
    Catalog(ObjectId),
}

impl fmt::Display for AccuracySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AccuracySource::CoreCatalog(id) => write!(f, "core catalog ({id})"),
            AccuracySource::CallerSupplied => f.write_str("caller-supplied"),
            AccuracySource::Catalog(id) => write!(f, "catalog ({id})"),
        }
    }
}

/// The first accuracy dimension. Is this step's formula the definition,
/// or an approximation with a stated accuracy?
///
/// Non-exhaustive. Treat an unrecognized variant as a status you cannot
/// interpret, never as exact.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum DefinitionalStatus {
    /// The formula is the definition; the step contributes zero to a
    /// composed accuracy figure.
    Exact,
    /// An approximation with a stated accuracy, source-traced.
    Stated {
        /// The stated accuracy in meters; finite and strictly positive.
        meters: f64,
        /// Where the figure comes from.
        source: AccuracySource,
    },
}

// ===========================================================================
// Fitness and per-step accuracy
// ===========================================================================

/// The second accuracy dimension, structured words on the method's
/// fitness, never a number. There is one variant per note (P7). A
/// method carries the notes its definition demands, in a fixed
/// method-defined order, and an empty list where nothing needs saying
/// is itself information.
///
/// Non-exhaustive. Treat an unrecognized variant as a fitness statement
/// you cannot interpret. Render its text, never drop it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum FitnessNote {
    /// The 7-parameter Helmert conventions. The rotation matrix is
    /// linearized, and the inverse solves that forward system exactly.
    ExactSevenParameterInverse,
    /// Popular Visualisation Pseudo Mercator is exact for its own
    /// definition, a visualization convention rather than a measurement
    /// surface.
    VisualizationConvention,
    /// Methods whose defining inverse is a truncated series. The series
    /// does not exactly invert the forward, a property of the method.
    SeriesInverse,
    /// Transverse Mercator's formula-family identity. The JHS and USGS
    /// statements of the method differ away from the central meridian
    /// and must not be mixed.
    JhsFormulaIdentity,
}

impl fmt::Display for FitnessNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Each rendering is a fixed wording, asserted byte for byte by the
        // tests.
        f.write_str(match self {
            FitnessNote::ExactSevenParameterInverse => {
                "Linearized rotation matrix; the inverse solves the forward system exactly, so \
                 forward then inverse reproduces the input to machine precision."
            }
            FitnessNote::VisualizationConvention => {
                "Exact for its own definition; not a conformal ellipsoidal projection. \
                 Positions, scale, and angles on this grid differ from ellipsoidal \
                 Mercator; it is a visualization convention, not a measurement surface."
            }
            FitnessNote::SeriesInverse => {
                "Inverse is the defining series; forward then inverse reproduces the \
                 input to within its truncation, characterized in the tolerance report."
            }
            FitnessNote::JhsFormulaIdentity => {
                "Computed with the JHS (Kr\u{fc}ger) formulas; more than 4\u{b0} from the \
                 central meridian, results differ from the USGS formulas for the same \
                 method, and the two must not be mixed."
            }
        })
    }
}

/// One step's accuracy statement, its definitional status plus the
/// method's fitness notes in the method's fixed order.
#[derive(Clone, PartialEq, Debug)]
pub struct StepAccuracy {
    status: DefinitionalStatus,
    fitness: Vec<FitnessNote>,
}

impl StepAccuracy {
    /// A definitionally exact step, with the fitness notes the method's
    /// definition demands, in the method's fixed order. The Popular
    /// Visualisation Pseudo Mercator is exact for its own definition yet
    /// is not what its name suggests to a measuring user, so its caveat
    /// rides on every accuracy-bearing surface; every method whose
    /// defining inverse is a truncated series carries the series note
    /// (the numbers live in the tolerance report, never in the note);
    /// Transverse Mercator carries the series note first and the
    /// formula-identity note second; every other conversion carries
    /// none, and an empty list where nothing needs saying is itself
    /// information.
    #[must_use]
    pub(crate) fn exact_for_method(method: &crate::method::Method) -> Self {
        let mut accuracy = Self::exact();
        match method {
            crate::method::Method::PopularVisualisationPseudoMercator(_) => {
                accuracy.fitness = vec![FitnessNote::VisualizationConvention];
            }
            crate::method::Method::MercatorVariantA(_) => {
                accuracy.fitness = vec![FitnessNote::SeriesInverse];
            }
            crate::method::Method::TransverseMercator(_) => {
                accuracy.fitness =
                    vec![FitnessNote::SeriesInverse, FitnessNote::JhsFormulaIdentity];
            }
            _ => {}
        }
        accuracy
    }

    /// A definitionally exact step with no fitness caveat.
    #[must_use]
    pub(crate) fn exact() -> Self {
        Self {
            status: DefinitionalStatus::Exact,
            fitness: Vec::new(),
        }
    }

    /// A stated accuracy.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::NonFiniteValue`] when the figure is NaN or
    ///   infinite.
    /// - [`ConstructionError::NonPositiveValue`] when the figure is not
    ///   strictly positive.
    pub(crate) fn stated(meters: f64, source: AccuracySource) -> Result<Self, ConstructionError> {
        if !meters.is_finite() {
            return Err(ConstructionError::NonFiniteValue {
                field: "stated accuracy",
            });
        }
        if meters <= 0.0 {
            return Err(ConstructionError::NonPositiveValue {
                field: "stated accuracy",
            });
        }
        Ok(Self {
            status: DefinitionalStatus::Stated { meters, source },
            fitness: Vec::new(),
        })
    }

    /// A stated accuracy carrying the method's own fitness note where its
    /// method has one. The 7-parameter Helmert conventions carry the
    /// linearized-rotation reversibility sentence, and everything else
    /// carries none.
    ///
    /// # Errors
    ///
    /// As [`StepAccuracy::stated`].
    pub(crate) fn stated_for_method(
        meters: f64,
        source: AccuracySource,
        method: &crate::method::Method,
    ) -> Result<Self, ConstructionError> {
        let mut accuracy = Self::stated(meters, source)?;
        if matches!(
            method,
            crate::method::Method::PositionVectorTransformation(_)
                | crate::method::Method::CoordinateFrameRotation(_)
        ) {
            accuracy.fitness = vec![FitnessNote::ExactSevenParameterInverse];
        }
        Ok(accuracy)
    }

    /// The stated accuracy of a compile-time validated catalog entry,
    /// with the method's own fitness notes. Infallible on purpose: it is
    /// called only from the validated-token path, whose `const` validator
    /// proved the figure positive and finite, so the fallible checks of
    /// [`StepAccuracy::stated`] have already run.
    #[must_use]
    pub(crate) fn stated_validated(
        meters: f64,
        source: AccuracySource,
        method: &crate::method::Method,
    ) -> Self {
        let fitness = if matches!(
            method,
            crate::method::Method::PositionVectorTransformation(_)
                | crate::method::Method::CoordinateFrameRotation(_)
        ) {
            vec![FitnessNote::ExactSevenParameterInverse]
        } else {
            Vec::new()
        };
        Self {
            status: DefinitionalStatus::Stated { meters, source },
            fitness,
        }
    }

    /// The definitional status.
    #[must_use]
    pub fn status(&self) -> &DefinitionalStatus {
        &self.status
    }

    /// The method's fitness notes, in the method's fixed order; empty
    /// where nothing needs saying.
    #[must_use]
    pub fn fitness(&self) -> &[FitnessNote] {
        &self.fitness
    }
}

impl fmt::Display for DefinitionalStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DefinitionalStatus::Exact => f.write_str("definitionally exact"),
            DefinitionalStatus::Stated { meters, source } => {
                write!(f, "stated accuracy {meters} m ({source})")
            }
        }
    }
}

impl fmt::Display for StepAccuracy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.status)?;
        for note in &self.fitness {
            write!(f, "; fitness: {note}")?;
        }
        Ok(())
    }
}

// ===========================================================================
// Composition
// ===========================================================================

/// A datum-ensemble spread carried into a composed accuracy. It is the
/// price, in meters, of an endpoint that names an ensemble rather than a
/// single realization, entered as its own contribution line per the
/// frame-pair semantics.
#[derive(Clone, PartialEq, Debug)]
pub struct EnsembleSpread {
    /// Which pipeline endpoint names the ensemble.
    pub(crate) end: crate::method::PipelineEnd,
    /// The ensemble's identity.
    pub(crate) ensemble: ObjectId,
    /// The registry-stated ensemble accuracy, in meters.
    pub(crate) meters: f64,
}

impl EnsembleSpread {
    /// Which pipeline endpoint names the ensemble.
    #[must_use]
    pub fn end(&self) -> crate::method::PipelineEnd {
        self.end
    }

    /// The ensemble's identity.
    #[must_use]
    pub fn ensemble(&self) -> &ObjectId {
        &self.ensemble
    }

    /// The registry-stated spread, in meters.
    #[must_use]
    pub fn meters(&self) -> f64 {
        self.meters
    }
}

/// One stated step's contribution to a composed upper bound.
#[derive(Clone, PartialEq, Debug)]
pub struct StepContribution {
    step_index: usize,
    method: ObjectId,
    meters: f64,
    source: AccuracySource,
}

impl StepContribution {
    /// Position of the contributing step in the pipeline, 0-based.
    #[must_use]
    pub fn step_index(&self) -> usize {
        self.step_index
    }

    /// The contributing step's method identity.
    #[must_use]
    pub fn method(&self) -> &ObjectId {
        &self.method
    }

    /// The contribution in meters.
    #[must_use]
    pub fn meters(&self) -> f64 {
        self.meters
    }

    /// Where the contributing figure comes from.
    #[must_use]
    pub fn source(&self) -> &AccuracySource {
        &self.source
    }
}

/// A pipeline's composed accuracy, either exact or a conservative upper
/// bound with its per-step breakdown retained.
///
/// Non-exhaustive. Treat an unrecognized variant as an accuracy you
/// cannot interpret, never as exact.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum ComposedAccuracy {
    /// Every step is definitionally exact. This is a statement about the
    /// definitions, never "plus or minus zero meters" about the
    /// implementation; implementation agreement is characterized in the
    /// versioned tolerance reports.
    Exact,
    /// At least one step states a figure; the total is their conservative
    /// sum, an upper bound, with the uncollapsed breakdown.
    UpperBound {
        /// The conservative sum in meters.
        meters: f64,
        /// The stated steps' contributions, in step order.
        contributions: Vec<StepContribution>,
        /// Datum-ensemble spreads carried by the endpoints, after the
        /// step contributions in the sum.
        ensemble_spreads: Vec<EnsembleSpread>,
    },
}

impl ComposedAccuracy {
    /// Composes per-step accuracies by conservative summation. Exact
    /// contributes zero and stated figures add. The breakdown is
    /// retained.
    pub(crate) fn compose<'a>(
        steps: impl Iterator<Item = (usize, &'a ObjectId, &'a StepAccuracy)>,
        ensemble_spreads: Vec<EnsembleSpread>,
    ) -> Self {
        let mut contributions = Vec::new();
        let mut total = 0.0_f64;
        for (step_index, method, accuracy) in steps {
            if let DefinitionalStatus::Stated { meters, source } = accuracy.status() {
                total += meters;
                contributions.push(StepContribution {
                    step_index,
                    method: method.clone(),
                    meters: *meters,
                    source: source.clone(),
                });
            }
        }
        for spread in &ensemble_spreads {
            total += spread.meters;
        }
        if contributions.is_empty() && ensemble_spreads.is_empty() {
            ComposedAccuracy::Exact
        } else {
            ComposedAccuracy::UpperBound {
                meters: total,
                contributions,
                ensemble_spreads,
            }
        }
    }
}

impl ComposedAccuracy {
    /// The ensemble spreads carried by the composition; empty when the
    /// endpoints are single realizations (and always, when exact).
    #[must_use]
    pub fn ensemble_spreads(&self) -> &[EnsembleSpread] {
        match self {
            ComposedAccuracy::Exact => &[],
            ComposedAccuracy::UpperBound {
                ensemble_spreads, ..
            } => ensemble_spreads,
        }
    }
}

impl fmt::Display for ComposedAccuracy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ComposedAccuracy::Exact => f.write_str(
                "definitionally exact; implementation agreement is characterized in the versioned tolerance reports",
            ),
            ComposedAccuracy::UpperBound {
                meters,
                contributions,
                ensemble_spreads,
            } => {
                write!(
                    f,
                    "upper bound {meters} m (conservative sum over {} stated step{}",
                    contributions.len(),
                    if contributions.len() == 1 { "" } else { "s" }
                )?;
                if !ensemble_spreads.is_empty() {
                    write!(
                        f,
                        " and {} datum ensemble spread{}",
                        ensemble_spreads.len(),
                        if ensemble_spreads.len() == 1 { "" } else { "s" }
                    )?;
                }
                f.write_str(")")
            }
        }
    }
}

#[cfg(test)]
// Exact comparisons are intentional, since composition is plain
// summation of stored figures.
#[allow(clippy::float_cmp)]
mod tests {
    use alloc::string::ToString;

    use super::*;

    fn id(code: u32) -> ObjectId {
        ObjectId::epsg(code)
    }

    #[test]
    fn accuracy_exact_steps_compose_to_exact() {
        let steps = [(0usize, id(9843), StepAccuracy::exact())];
        let composed =
            ComposedAccuracy::compose(steps.iter().map(|(i, m, a)| (*i, m, a)), Vec::new());
        assert_eq!(composed, ComposedAccuracy::Exact);
        let rendered = composed.to_string();
        assert!(rendered.contains("definitionally exact"));
        assert!(rendered.contains("tolerance reports"));
        assert!(!rendered.contains("0 m"));
    }

    #[test]
    fn accuracy_stated_figures_sum_and_keep_the_breakdown() -> Result<(), ConstructionError> {
        let steps = [
            (0usize, id(1), StepAccuracy::exact()),
            (
                1usize,
                id(2),
                StepAccuracy::stated(2.0, AccuracySource::CoreCatalog(id(1188)))?,
            ),
            (
                2usize,
                id(3),
                StepAccuracy::stated(0.5, AccuracySource::CallerSupplied)?,
            ),
        ];
        let composed =
            ComposedAccuracy::compose(steps.iter().map(|(i, m, a)| (*i, m, a)), Vec::new());
        let ComposedAccuracy::UpperBound {
            meters,
            contributions,
            ensemble_spreads: _,
        } = composed
        else {
            panic!("a stated step must force an upper bound");
        };
        // Conservative summation, where exact contributes zero and
        // stated figures add.
        assert_eq!(meters, 2.5);
        assert_eq!(contributions.len(), 2);
        assert_eq!(contributions[0].step_index(), 1);
        assert_eq!(contributions[0].meters(), 2.0);
        assert_eq!(contributions[1].step_index(), 2);
        assert_eq!(contributions[1].source(), &AccuracySource::CallerSupplied);
        Ok(())
    }

    #[test]
    fn accuracy_stated_figure_is_validated() {
        assert!(StepAccuracy::stated(f64::NAN, AccuracySource::CallerSupplied).is_err());
        assert!(StepAccuracy::stated(0.0, AccuracySource::CallerSupplied).is_err());
        assert!(StepAccuracy::stated(-1.0, AccuracySource::CallerSupplied).is_err());
    }

    #[test]
    fn accuracy_fitness_is_words_not_numbers() {
        let note = FitnessNote::VisualizationConvention;
        assert!(note.to_string().contains("Exact for its own definition"));
        assert!(!note.to_string().chars().any(|c| c.is_ascii_digit()));
    }
}
