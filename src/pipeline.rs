// src/pipeline.rs

//! Pipelines.
//!
//! A pipeline is a validated chain of steps between a stated source and
//! target CRS. Everything that can be checked before a point exists is
//! checked at construction, namely step-chain interface compatibility
//! (arity, axis directions, units), endpoint agreement with the source and
//! target CRSs, the composed accuracy, the composed extent, and the
//! provenance record. A pipeline that builds can run, and a chain that
//! cannot state those things does not build.
//!
//! # The executor and its invariants
//!
//! Transformation is per point and never aborts a batch. Each point lands
//! in exactly one [`crate::outcome::PointOutcome`]. The executor enforces,
//! for every point:
//!
//! - **the door check**: non-finite input components are refused before
//!   any step runs;
//! - **the finiteness invariant**: after every step, every output
//!   component is checked, and a non-finite component becomes the typed
//!   per-point error. The check lives here, once, and no method, option,
//!   or mode bypasses it, so a non-finite coordinate is structurally
//!   unable to leave the engine;
//! - **the area check** (on by default). A point outside a step's stated
//!   extent is computed and explicitly degraded, or refused in strict
//!   mode. Turning the check off is a named, searchable departure.
//!
//! # Call posture
//!
//! The checking posture is a property of each call, not of the pipeline,
//! and every batch result echoes the options it ran under.

use alloc::boxed::Box;
use alloc::format;
use alloc::vec::Vec;
use core::fmt;

use crate::accuracy::{ComposedAccuracy, EnsembleSpread};
use crate::axis::{Axis, AxisDirection};
use crate::catalog::entry::Status;
use crate::crs::{Crs, CrsDefinition};
use crate::error::describe_datum_ambiguity;
use crate::extent::{Containment, Extent};
use crate::method::{PipelineConstructionError, PipelineEnd, Step, axes_equal};
use crate::outcome::{
    BatchError, BatchResult, DegradedFlag, DegradedFlags, PointOutcome, TransformError,
};
use crate::point::CoordKind;
use crate::provenance::{
    CatalogVersion, ComposedExtentState, DeprecationNote, EndpointSummary, Explanation,
    FallbackRecord, PipelineProvenance, StepExplanation,
};
use crate::unit::UnitKind;

// ===========================================================================
// TransformOptions
// ===========================================================================

/// The per-call checking posture.
///
/// [`TransformOptions::new`] constructs the standard posture: area check
/// on, lenient (out-of-area points are computed and explicitly degraded).
/// The departures are named so consumer code states them visibly:
/// [`TransformOptions::strict`] upgrades degradation to refusal, and
/// [`TransformOptions::area_check_off`] disables the area check.
///
/// Non-exhaustive: more options are added without breaking construction,
/// which always starts from [`TransformOptions::new`].
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct TransformOptions {
    strict: bool,
    area_check: bool,
}

impl TransformOptions {
    /// The standard posture, with the area check on and lenient.
    // Default is withheld on purpose. A checking posture is stated by
    // name (new, strict, area_check_off), never implied.
    #[allow(clippy::new_without_default)]
    #[must_use]
    pub fn new() -> Self {
        Self {
            strict: false,
            area_check: true,
        }
    }

    /// Upgrades degradation to refusal, so a point that would be
    /// degraded fails instead, carrying the same flags.
    #[must_use]
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    /// Disables the per-point area check. This is the explicit, searchable
    /// opt-out. Points outside a step's stated extent are then neither
    /// flagged nor refused, and their accuracy there is uncharacterized.
    #[must_use]
    pub fn area_check_off(mut self) -> Self {
        self.area_check = false;
        self
    }

    /// Whether degradation is upgraded to refusal.
    #[must_use]
    pub fn is_strict(&self) -> bool {
        self.strict
    }

    /// Whether the per-point area check runs.
    #[must_use]
    pub fn area_check_enabled(&self) -> bool {
        self.area_check
    }
}

// ===========================================================================
// Extent resolution (how a step's extent is evaluated per point)
// ===========================================================================

/// How to read a geographic longitude and latitude, in degrees, out of a
/// step's input tuple. It is resolved at construction so the per-point
/// check is total. A step whose interface cannot be resolved refuses the
/// extent at construction rather than skipping the check at run time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ExtentCheck {
    lon_axis: usize,
    lon_positive_east: bool,
    lon_to_degrees: AngularToDegrees,
    lat_axis: usize,
    lat_positive_north: bool,
    lat_to_degrees: AngularToDegrees,
}

/// Conversion of one angular axis value to degrees. The degree unit is
/// recognized by its exact factor and converts by identity (no rounding);
/// any other angular unit converts through radians with two
/// multiplications (at most 1 ulp each), negligible against any published
/// bounding box. Absurd magnitudes are wrapped by whole turns in the
/// native unit first, so the conversion cannot overflow.
#[derive(Clone, Copy, Debug)]
struct AngularToDegrees {
    radians_per_unit: f64,
}

impl AngularToDegrees {
    fn new(radians_per_unit: f64) -> Self {
        Self { radians_per_unit }
    }

    fn convert(self, value: f64) -> f64 {
        // Exact identity for the degree unit (factor pi/180, bit-compared,
        // since the catalog's degree carries exactly this value).
        if self.radians_per_unit.to_bits() == (core::f64::consts::PI / 180.0).to_bits() {
            return value;
        }
        let full_turn = (2.0 * core::f64::consts::PI) / self.radians_per_unit;
        let wrapped = if crate::math::exact::fabs(value) > 1.0e15 {
            crate::math::exact::rem_euclid(value, full_turn)
        } else {
            value
        };
        wrapped * self.radians_per_unit * (180.0 / core::f64::consts::PI)
    }
}

impl ExtentCheck {
    /// Resolves the longitude and latitude axes of an interface, which
    /// must be exactly one east-or-west and one north-or-south axis,
    /// both angular.
    pub(crate) fn resolve(axes: &[Axis]) -> Result<Self, PipelineConstructionError> {
        let mut lon: Option<(usize, bool)> = None;
        let mut lat: Option<(usize, bool)> = None;
        for (index, axis) in axes.iter().enumerate() {
            if axis.unit().kind() != UnitKind::Angular {
                continue;
            }
            let slot = match axis.direction() {
                AxisDirection::East | AxisDirection::West => &mut lon,
                AxisDirection::North | AxisDirection::South => &mut lat,
                _ => continue,
            };
            let positive = matches!(axis.direction(), AxisDirection::East | AxisDirection::North);
            if slot.replace((index, positive)).is_some() {
                return Err(extent_resolution_error());
            }
        }
        let (Some((lon_axis, lon_positive_east)), Some((lat_axis, lat_positive_north))) =
            (lon, lat)
        else {
            return Err(extent_resolution_error());
        };
        Ok(Self {
            lon_axis,
            lon_positive_east,
            lon_to_degrees: AngularToDegrees::new(axes[lon_axis].unit().base_factor()),
            lat_axis,
            lat_positive_north,
            lat_to_degrees: AngularToDegrees::new(axes[lat_axis].unit().base_factor()),
        })
    }

    /// The point's geographic longitude and latitude in degrees.
    fn lon_lat_degrees(&self, point: &[f64; 3]) -> (f64, f64) {
        let lon = self.lon_to_degrees.convert(point[self.lon_axis]);
        let lat = self.lat_to_degrees.convert(point[self.lat_axis]);
        (
            if self.lon_positive_east { lon } else { -lon },
            if self.lat_positive_north { lat } else { -lat },
        )
    }
}

/// Index of the first non-finite component among the meaningful ones.
fn first_non_finite(point: &[f64; 3], dimension: usize) -> Option<usize> {
    point
        .iter()
        .take(dimension)
        .position(|component| !component.is_finite())
}

fn extent_resolution_error() -> PipelineConstructionError {
    PipelineConstructionError::InvalidParameter {
        field: "step extent",
        reason: "an extent needs an input interface with exactly one east-or-west and one north-or-south angular axis",
    }
}

// ===========================================================================
// Pipeline
// ===========================================================================

/// A validated chain of steps between a source and a target CRS.
#[derive(Clone, Debug)]
pub struct Pipeline {
    source: Crs,
    target: Crs,
    steps: Vec<Step>,
    dimension: usize,
    accuracy: ComposedAccuracy,
    extent_state: ComposedExtentState,
    provenance: PipelineProvenance,
    /// Ensemble endpoints the frame flow allowed, with their spreads.
    /// This is empty for every pipeline whose endpoints are single
    /// realizations.
    ensemble_allowances: Vec<EnsembleSpread>,
}

/// Builder for [`Pipeline`]; obtained from [`Pipeline::builder`].
#[derive(Clone, Debug)]
pub struct PipelineBuilder {
    source: Crs,
    target: Crs,
    steps: Vec<Step>,
    strict: bool,
}

impl Pipeline {
    /// Starts building a pipeline between a stated source and target CRS.
    #[must_use]
    pub fn builder(source: &Crs, target: &Crs) -> PipelineBuilder {
        PipelineBuilder {
            source: source.clone(),
            target: target.clone(),
            steps: Vec::new(),
            strict: false,
        }
    }

    /// The source CRS.
    #[must_use]
    pub fn source(&self) -> &Crs {
        &self.source
    }

    /// The target CRS.
    #[must_use]
    pub fn target(&self) -> &Crs {
        &self.target
    }

    /// The steps, in order.
    #[must_use]
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The composed accuracy, breakdown retained.
    #[must_use]
    pub fn accuracy(&self) -> &ComposedAccuracy {
        &self.accuracy
    }

    /// Transforms 2D points.
    ///
    /// # Errors
    ///
    /// [`BatchError::ArityMismatch`] when the pipeline's interfaces are
    /// not 2-dimensional. Everything per point is a
    /// [`PointOutcome`], never a batch error.
    pub fn transform_2d(
        &self,
        points: &[crate::point::Coord2],
        options: &TransformOptions,
    ) -> Result<BatchResult<crate::point::Coord2>, BatchError> {
        self.transform(points, options)
    }

    /// Transforms 3D points.
    ///
    /// # Errors
    ///
    /// [`BatchError::ArityMismatch`] when the pipeline's interfaces are
    /// not 3-dimensional. Everything per point is a
    /// [`PointOutcome`], never a batch error.
    pub fn transform_3d(
        &self,
        points: &[crate::point::Coord3],
        options: &TransformOptions,
    ) -> Result<BatchResult<crate::point::Coord3>, BatchError> {
        self.transform(points, options)
    }

    fn transform<P: CoordKind>(
        &self,
        points: &[P],
        options: &TransformOptions,
    ) -> Result<BatchResult<P>, BatchError> {
        if P::DIMENSION != self.dimension {
            return Err(BatchError::ArityMismatch {
                pipeline_dimension: self.dimension,
                point_dimension: P::DIMENSION,
            });
        }
        // An ensemble allowance is known before any point is touched, and
        // the strict posture refuses it for every point identically, so
        // the refusal is batch-level, not a per-point surprise.
        if options.is_strict()
            && let Some(allowance) = self.ensemble_allowances.first()
        {
            return Err(BatchError::StrictEnsembleEndpoint {
                end: allowance.end(),
                ensemble: allowance.ensemble().clone(),
                spread_m: allowance.meters(),
            });
        }
        let outcomes = points
            .iter()
            .map(|point| self.transform_one(point.to_array(), options))
            .collect();
        Ok(BatchResult::new(outcomes, options.clone()))
    }

    /// The executor runs the door check, the steps with the finiteness
    /// invariant, the area check, and the posture mapping (module
    /// documentation).
    fn transform_one<P: CoordKind>(
        &self,
        mut point: [f64; 3],
        options: &TransformOptions,
    ) -> PointOutcome<P> {
        // The door check refuses non-finite input before any step.
        if let Some(axis) = first_non_finite(&point, self.dimension) {
            return PointOutcome::Failed(TransformError::NonFiniteInput { axis });
        }
        let mut flags: Option<DegradedFlags> = None;
        for (step_index, step) in self.steps.iter().enumerate() {
            // The area check runs against the step's input, where the
            // extent's interpretation was resolved at build time.
            if options.area_check_enabled()
                && let (Some(extent), Some(check)) = (step.extent(), step.extent_check.as_ref())
            {
                let (lon, lat) = check.lon_lat_degrees(&point);
                match extent.contains(lon, lat) {
                    Ok(Containment::Outside) => match &mut flags {
                        Some(existing) => existing.insert(DegradedFlag::OutsideAreaOfUse),
                        None => flags = Some(DegradedFlags::new(DegradedFlag::OutsideAreaOfUse)),
                    },
                    Ok(_) => {}
                    // Unreachable, because the components were verified
                    // finite and the degree conversion wraps before it
                    // could overflow. If it ever fired, a non-finite query
                    // is what it would mean, and that is what is said.
                    Err(_) => {
                        return PointOutcome::Failed(TransformError::NonFiniteInput { axis: 0 });
                    }
                }
            }
            point = match crate::methods::apply(step.method(), point, self.dimension) {
                Ok(computed) => computed,
                // A kernel's domain refusal, knowable before computing,
                // typed with the published boundary and the refusing
                // step's method identity.
                Err(crate::methods::KernelRefusal::OutOfDomain { detail }) => {
                    return PointOutcome::Failed(TransformError::OutOfDomain {
                        method: step.method_id().clone(),
                        detail,
                    });
                }
                // A kernel's range refusal, for valid input with no
                // demonstrated accuracy there. It is always a refusal,
                // in every mode, and no option relaxes it.
                Err(crate::methods::KernelRefusal::OutsideCharacterizedRange {
                    method,
                    quantity,
                    value,
                    maximum,
                }) => {
                    return PointOutcome::Failed(TransformError::OutsideCharacterizedRange {
                        step_index,
                        method,
                        quantity,
                        value,
                        maximum,
                    });
                }
            };
            // The finiteness invariant. No step output may carry a
            // non-finite component, whatever the method, option, or mode.
            if let Some(axis) = first_non_finite(&point, self.dimension) {
                return PointOutcome::Failed(TransformError::NonFiniteResult {
                    axis,
                    step_index,
                    method: step.method_id().clone(),
                });
            }
        }
        match flags {
            None => PointOutcome::Transformed(P::from_array(point)),
            Some(flags) if options.is_strict() => {
                PointOutcome::Failed(TransformError::DegradedInStrictMode { flags })
            }
            Some(flags) => PointOutcome::Degraded {
                point: P::from_array(point),
                flags,
            },
        }
    }

    /// The exact inverse pipeline, with source and target swapped and
    /// each step inverted, in reverse order, rebuilt through the same
    /// validation as any other pipeline.
    ///
    /// # Errors
    ///
    /// Propagates [`PipelineConstructionError`] from the rebuild. Every
    /// method this crate provides is invertible, so a pipeline that built
    /// once rebuilds inverted.
    pub fn inverse(&self) -> Result<Pipeline, PipelineConstructionError> {
        let mut builder = Pipeline::builder(&self.target, &self.source);
        for step in self.steps.iter().rev() {
            builder = builder.step(step.inverted()?);
        }
        builder.build()
    }

    /// The pipeline's explanation, structured facts with a rendering.
    #[must_use]
    pub fn explanation(&self) -> Explanation {
        let steps = self
            .steps
            .iter()
            .map(|step| {
                StepExplanation::new(
                    step.method_id().clone(),
                    step.method_name(),
                    step.parameter_source().clone(),
                    step.accuracy().clone(),
                )
            })
            .collect();
        let datum_notes = describe_datum_ambiguity(&self.source, &self.target)
            .into_iter()
            .collect();
        let frame_notes = self
            .ensemble_allowances
            .iter()
            .map(|allowance| {
                format!(
                    "{} endpoint references datum ensemble {} (spread {} m); ensemble membership \
                     of the declared frame pair is not verifiable without catalog data, so the \
                     spread is carried as its own accuracy contribution.",
                    allowance.end(),
                    allowance.ensemble(),
                    allowance.meters()
                )
            })
            .collect();
        // One deprecation note per deprecated component, in the fixed
        // order: source CRS, target CRS, then each step.
        let mut deprecations = Vec::new();
        push_deprecation(
            &mut deprecations,
            self.source.id(),
            self.source.record_name(),
            self.source.status(),
        );
        push_deprecation(
            &mut deprecations,
            self.target.id(),
            self.target.record_name(),
            self.target.status(),
        );
        for step in &self.steps {
            push_deprecation(
                &mut deprecations,
                &step.component_id(),
                step.record_name(),
                step.status(),
            );
        }
        // The catalog version line is filled when any component came from
        // a loaded catalog; a core-only pipeline keeps its existing line
        // (the core catalog versions with the crate itself).
        let catalog_version = self
            .source
            .catalog
            .into_iter()
            .chain(self.steps.iter().filter_map(|step| step.catalog))
            .chain(self.target.catalog)
            .next()
            .map(CatalogVersion::from_identity);
        Explanation::new(
            endpoint_summary(&self.source),
            endpoint_summary(&self.target),
            self.provenance,
            steps,
            deprecations,
            self.accuracy.clone(),
            self.extent_state.clone(),
            datum_notes,
            frame_notes,
            catalog_version,
            FallbackRecord::None,
        )
    }
}

/// Appends a deprecation note when the component's status is a
/// deprecation.
fn push_deprecation(
    notes: &mut Vec<DeprecationNote>,
    id: &crate::authority::ObjectId,
    name: Option<&'static str>,
    status: Status,
) {
    if let Status::Deprecated { successors, .. } = status {
        notes.push(DeprecationNote {
            id: id.clone(),
            name,
            successors,
        });
    }
}

impl PipelineBuilder {
    /// Appends a step.
    #[must_use]
    pub fn step(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }

    /// The strict construction posture: `build` refuses a pipeline with a
    /// deprecated component (the source CRS, the target CRS, or any step),
    /// so strict work never builds on a record the registry has retired.
    /// Distinct from [`TransformOptions::strict`], the transform-time posture.
    #[must_use]
    pub fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    /// Validates and builds the pipeline. It checks that the chain is
    /// non-empty, chain-compatible, and endpoint-agreeing; composes
    /// accuracy and extent; and records provenance as caller-stated.
    ///
    /// # Errors
    ///
    /// - [`PipelineConstructionError::EmptyPipeline`] with no steps.
    /// - [`PipelineConstructionError::IncompatibleSteps`] where adjacent
    ///   interfaces disagree.
    /// - [`PipelineConstructionError::EndpointMismatch`] where the outer
    ///   interfaces disagree with the source or target CRS.
    pub fn build(self) -> Result<Pipeline, PipelineConstructionError> {
        // The strict construction refusal (D77), in the deprecation
        // lines' order: source, target, then each step.
        if self.strict {
            if self.source.status().is_deprecated() {
                return Err(PipelineConstructionError::DeprecatedComponent {
                    component: self.source.id().clone(),
                });
            }
            if self.target.status().is_deprecated() {
                return Err(PipelineConstructionError::DeprecatedComponent {
                    component: self.target.id().clone(),
                });
            }
            if let Some(step) = self.steps.iter().find(|step| step.status().is_deprecated()) {
                return Err(PipelineConstructionError::DeprecatedComponent {
                    component: step.component_id(),
                });
            }
        }
        let Some(first) = self.steps.first() else {
            return Err(PipelineConstructionError::EmptyPipeline);
        };
        for (index, pair) in self.steps.windows(2).enumerate() {
            if !axes_equal(pair[0].output_axes(), pair[1].input_axes()) {
                return Err(PipelineConstructionError::IncompatibleSteps {
                    position: index + 1,
                });
            }
        }
        if !axes_equal(crs_axes(&self.source), first.input_axes()) {
            return Err(PipelineConstructionError::EndpointMismatch {
                end: PipelineEnd::Source,
            });
        }
        // Non-empty, so `first` exists and `last` does too. The windows
        // check above makes every interior interface agree.
        let last_output = self.steps.last().map(Step::output_axes).unwrap_or_default();
        if !axes_equal(crs_axes(&self.target), last_output) {
            return Err(PipelineConstructionError::EndpointMismatch {
                end: PipelineEnd::Target,
            });
        }
        let ensemble_allowances = self.validate_frame_flow()?;
        let dimension = first.input_axes().len();
        let accuracy = ComposedAccuracy::compose(
            self.steps
                .iter()
                .enumerate()
                .map(|(index, step)| (index, step.method_id(), step.accuracy())),
            ensemble_allowances.clone(),
        );
        let extent_state = compose_extents(&self.steps);
        Ok(Pipeline {
            source: self.source,
            target: self.target,
            steps: self.steps,
            dimension,
            accuracy,
            extent_state,
            provenance: PipelineProvenance::CallerStated,
            ensemble_allowances,
        })
    }

    /// Frame flow. Conversions change representation, never datum, so
    /// they carry the running frame through unchanged. A transformation
    /// step transitions it along its declared frame pair, in order, and
    /// the flow must land on the target's frame. A single-realization
    /// frame must match a declared frame exactly. An ensemble endpoint
    /// builds against any declared frame, with three mandatory
    /// consequences (a frame note, the ensemble spread as its own
    /// accuracy contribution, and refusal under the strict posture).
    /// After a transformation the running frame is a declared identity,
    /// never an endpoint datum, so ensemble allowances can only arise at
    /// the endpoints.
    fn validate_frame_flow(&self) -> Result<Vec<EnsembleSpread>, PipelineConstructionError> {
        let mut current = self.source.datum().id().clone();
        let mut current_spread = match self.source.datum().ensemble_status() {
            crate::datum::EnsembleStatus::Ensemble { accuracy_m } => Some(accuracy_m),
            _ => None,
        };
        let mut ensemble_allowances: Vec<EnsembleSpread> = Vec::new();
        let mut has_transformation = false;
        for step in &self.steps {
            let Some((from, to)) = step.frame_pair() else {
                continue;
            };
            has_transformation = true;
            if let Some(spread) = current_spread {
                ensemble_allowances.push(crate::accuracy::EnsembleSpread {
                    end: PipelineEnd::Source,
                    ensemble: current.clone(),
                    meters: spread,
                });
            } else if current != *from {
                return Err(PipelineConstructionError::FramePairMismatch(Box::new(
                    crate::method::FramePairMismatchDetail {
                        declared_source: from.clone(),
                        declared_target: to.clone(),
                        found_source: current,
                        found_target: self.target.datum().id().clone(),
                    },
                )));
            }
            current = to.clone();
            current_spread = None;
        }
        let target_datum = self.target.datum();
        if has_transformation {
            // Whether the flow landed on the target identity or not, an
            // ensemble target absorbs the step as a priced allowance; a
            // single-realization target must have been landed on exactly.
            if let crate::datum::EnsembleStatus::Ensemble { accuracy_m } =
                target_datum.ensemble_status()
            {
                ensemble_allowances.push(crate::accuracy::EnsembleSpread {
                    end: PipelineEnd::Target,
                    ensemble: target_datum.id().clone(),
                    meters: accuracy_m,
                });
            } else if current != *target_datum.id() {
                // The last transformation's declared pair, for the
                // mismatch report; a transformation exists on this path.
                let declared = self
                    .steps
                    .iter()
                    .rev()
                    .find_map(Step::frame_pair)
                    .cloned()
                    .unwrap_or_else(|| (current.clone(), current.clone()));
                return Err(PipelineConstructionError::FramePairMismatch(Box::new(
                    crate::method::FramePairMismatchDetail {
                        declared_source: declared.0,
                        declared_target: declared.1,
                        found_source: self.source.datum().id().clone(),
                        found_target: target_datum.id().clone(),
                    },
                )));
            }
        } else if self.steps.iter().any(|step| {
            matches!(
                step.method(),
                crate::method::Method::GeographicGeocentric(_)
                    | crate::method::Method::MercatorVariantA(_)
                    | crate::method::Method::PopularVisualisationPseudoMercator(_)
                    | crate::method::Method::TransverseMercator(_)
            )
        }) && !matches!(
            self.source.same_datum(&self.target),
            crate::datum::DatumSameness::SameFrame
        ) {
            // The standing rule for pipelines without a transformation
            // is that a conversion alone never bridges frames.
            // Projections join the geographic/geocentric conversion
            // under it, because a projection also changes
            // representation, never datum.
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Geographic/geocentric conversions",
                reason: "source and target must reference the same frame; \
                         this conversion changes representation, not datum",
            });
        }
        Ok(ensemble_allowances)
    }
}

/// The axes of a CRS's own coordinate system (a projected CRS's Cartesian
/// axes; its base's axes belong to the base).
fn crs_axes(crs: &Crs) -> &[Axis] {
    match crs.definition() {
        CrsDefinition::Geographic { cs, .. } => cs.axes(),
        CrsDefinition::Geocentric { cs, .. } | CrsDefinition::Projected { cs, .. } => cs.axes(),
    }
}

fn endpoint_summary(crs: &Crs) -> EndpointSummary {
    let kind = match crs.definition() {
        CrsDefinition::Geographic { cs, .. } => {
            if cs.dimension() == 2 {
                "geographic, 2D"
            } else {
                "geographic, 3D"
            }
        }
        CrsDefinition::Geocentric { .. } => "geocentric",
        CrsDefinition::Projected { .. } => "projected",
    };
    EndpointSummary::new(crs.id().clone(), kind)
}

/// Composes the step extents into the explanation's extent state. The
/// per-point check never reads this; it evaluates each step's own extent.
fn compose_extents(steps: &[Step]) -> ComposedExtentState {
    let extents: Vec<&Extent> = steps.iter().filter_map(Step::extent).collect();
    let Some((first, rest)) = extents.split_first() else {
        return ComposedExtentState::NoneStated;
    };
    // One extent composes with nothing, so it is the composed extent as
    // stated, a multi-box extent included (D85).
    if rest.is_empty() {
        return ComposedExtentState::Single((*first).clone());
    }
    // The pairwise intersection below is a single-box computation; a
    // multi-box extent makes the intersection more than one box, like an
    // antimeridian-crossing box, and each step's extent still applies per
    // point.
    let Extent::BoundingBox(mut bbox) = (*first).clone() else {
        return ComposedExtentState::NotSingleBox;
    };
    for extent in rest {
        let Extent::BoundingBox(other) = extent else {
            return ComposedExtentState::NotSingleBox;
        };
        if bbox.crosses_antimeridian() || other.crosses_antimeridian() {
            return ComposedExtentState::NotSingleBox;
        }
        let west = crate::math::exact::fmax(bbox.west_deg(), other.west_deg());
        let south = crate::math::exact::fmax(bbox.south_deg(), other.south_deg());
        let east = crate::math::exact::fmin(bbox.east_deg(), other.east_deg());
        let north = crate::math::exact::fmin(bbox.north_deg(), other.north_deg());
        if west > east || south > north {
            return ComposedExtentState::EmptyIntersection;
        }
        match crate::extent::GeographicBbox::new(west, south, east, north) {
            Ok(intersection) => bbox = intersection,
            // Unreachable, because the intersection of two valid boxes
            // with west <= east and south <= north is a valid box.
            // Stated rather than assumed.
            Err(_) => return ComposedExtentState::NotSingleBox,
        }
    }
    ComposedExtentState::Single(Extent::BoundingBox(bbox))
}

impl fmt::Display for Pipeline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.explanation())
    }
}
