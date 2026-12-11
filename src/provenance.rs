// src/provenance.rs

//! Pipeline provenance and explanation.
//!
//! Provenance is recorded when a pipeline is constructed, because the
//! facts it states (who chose this pipeline) exist only at that moment and
//! are unrecoverable afterward. The explanation is structured data first, with a
//! [`core::fmt::Display`] rendering built from the structured facts alone.
//!
//! Two slots are present by design even where nothing fills them. The
//! catalog-version slot is `None` because the core catalog versions with
//! the crate itself, and it says so rather than inventing a version. The
//! fallback record reads "none" for every pipeline this crate builds,
//! because a fallback that cannot be recorded is a fallback that could
//! happen silently.

use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;

use crate::accuracy::{AccuracySource, ComposedAccuracy, StepAccuracy};
use crate::authority::ObjectId;
use crate::error::AmbiguityReport;
use crate::extent::Extent;

// ===========================================================================
// Provenance and fallback
// ===========================================================================

/// How this pipeline came to exist.
///
/// Non-exhaustive: variants may be added. Treat an unrecognized variant as a
/// provenance you cannot interpret. The pipeline's steps still say what it
/// does, but not who chose it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum PipelineProvenance {
    /// The caller stated every step; the engine validated and recorded
    /// them, and vouches for the composition, not the choice.
    CallerStated,
}

impl fmt::Display for PipelineProvenance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PipelineProvenance::CallerStated => f.write_str("caller-stated"),
        }
    }
}

/// Whether any fallback was taken building or running this pipeline.
///
/// Always [`FallbackRecord::None`] for the pipelines this crate builds.
/// Non-exhaustive: variants may be added. Treat an unrecognized variant as a
/// fallback you were not told about, which is exactly what this slot exists to
/// prevent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum FallbackRecord {
    /// No fallback was taken.
    None,
}

impl fmt::Display for FallbackRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FallbackRecord::None => f.write_str("none"),
        }
    }
}

// ===========================================================================
// Catalog version
// ===========================================================================

/// The version of a loaded registry catalog. The slot that holds this
/// type is filled when any pipeline component came from a loaded catalog
/// (D72); for a core-only pipeline it stays `None` and says that the
/// core catalog versions with the crate rather than inventing a version.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CatalogVersion {
    version: Box<str>,
}

impl CatalogVersion {
    /// The rendered identity of the catalog a component came from:
    /// dataset, release, crate, and completeness, so a regenerated subset
    /// can never pass for the full catalog.
    pub(crate) fn from_identity(identity: &crate::catalog::CatalogIdentity) -> Self {
        Self {
            version: identity.to_string().into_boxed_str(),
        }
    }

    /// The version as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.version
    }
}

// ===========================================================================
// Deprecation lines
// ===========================================================================

/// One deprecated component of a pipeline, for the explanation's
/// deprecation lines (D77). The structured facts are readable from the
/// pipeline itself (the endpoints' and steps' own `status` accessors);
/// this carries what the rendering needs.
#[derive(Clone, Debug)]
pub(crate) struct DeprecationNote {
    pub(crate) id: ObjectId,
    pub(crate) name: Option<&'static str>,
    pub(crate) successors: &'static [crate::catalog::record::RecordId],
}

impl fmt::Display for DeprecationNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "deprecated: {}", self.id)?;
        if let Some(name) = self.name {
            write!(f, " ({name})")?;
        }
        match self.successors {
            [] => write!(f, "; the registry names no replacement"),
            [only] => write!(f, "; the registry names {only} as its replacement"),
            [first, second] => write!(
                f,
                "; the registry names {first} and {second} as its replacements"
            ),
            [head @ .., last] => {
                f.write_str("; the registry names ")?;
                for successor in head {
                    write!(f, "{successor}, ")?;
                }
                write!(f, "and {last} as its replacements")
            }
        }
    }
}

// ===========================================================================
// Step and endpoint views
// ===========================================================================

/// One step of an explanation, with the method's identity and name,
/// where its parameters came from, and its accuracy contribution.
#[derive(Clone, Debug)]
pub struct StepExplanation {
    method: ObjectId,
    method_name: Box<str>,
    parameter_source: AccuracySource,
    accuracy: StepAccuracy,
}

impl StepExplanation {
    pub(crate) fn new(
        method: ObjectId,
        method_name: &str,
        parameter_source: AccuracySource,
        accuracy: StepAccuracy,
    ) -> Self {
        Self {
            method,
            method_name: method_name.into(),
            parameter_source,
            accuracy,
        }
    }

    /// The method identity (registry or engine-defined).
    #[must_use]
    pub fn method(&self) -> &ObjectId {
        &self.method
    }

    /// The method's published (or engine-defined) name.
    #[must_use]
    pub fn method_name(&self) -> &str {
        &self.method_name
    }

    /// Where the step's parameters came from.
    #[must_use]
    pub fn parameter_source(&self) -> &AccuracySource {
        &self.parameter_source
    }

    /// The step's accuracy statement.
    #[must_use]
    pub fn accuracy(&self) -> &StepAccuracy {
        &self.accuracy
    }

    fn is_engine_defined(&self) -> bool {
        self.method.authority().as_str() == "GEODESIA"
    }
}

/// An endpoint of an explanation, holding the CRS's identity and a kind
/// summary.
#[derive(Clone, Debug)]
pub struct EndpointSummary {
    id: ObjectId,
    kind: &'static str,
}

impl EndpointSummary {
    pub(crate) fn new(id: ObjectId, kind: &'static str) -> Self {
        Self { id, kind }
    }

    /// The CRS identity.
    #[must_use]
    pub fn id(&self) -> &ObjectId {
        &self.id
    }

    /// The kind summary, e.g. `"geographic (2D)"`.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        self.kind
    }
}

// ===========================================================================
// Explanation
// ===========================================================================

/// How the composed extent is stated in the rendering. The per-point area
/// check never reads this. It evaluates every step's own extent, exactly.
#[derive(Clone, Debug)]
pub(crate) enum ComposedExtentState {
    /// No step carries an extent; there is nothing to compose.
    NoneStated,
    /// The intersection of the step extents, as a single box.
    Single(Extent),
    /// Step extents exist but their intersection is not representable as
    /// one bounding box (an antimeridian-crossing extent is involved);
    /// each step's extent still applies per point.
    NotSingleBox,
    /// The step extents do not overlap, so every point is outside at
    /// least one step's extent.
    EmptyIntersection,
}

/// A pipeline's explanation, structured facts with a rendering.
///
/// Every field is readable; the `Display` rendering is built from these
/// fields alone, so anything the rendering says, a program can also read.
#[derive(Clone, Debug)]
pub struct Explanation {
    source: EndpointSummary,
    target: EndpointSummary,
    provenance: PipelineProvenance,
    steps: Vec<StepExplanation>,
    deprecations: Vec<DeprecationNote>,
    accuracy: ComposedAccuracy,
    extent: ComposedExtentState,
    datum_notes: Vec<AmbiguityReport>,
    frame_notes: Vec<String>,
    catalog_version: Option<CatalogVersion>,
    fallback: FallbackRecord,
}

impl Explanation {
    // Crate-internal, field-for-field record constructor; the argument
    // count is the field inventory, which is the point of the type.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        source: EndpointSummary,
        target: EndpointSummary,
        provenance: PipelineProvenance,
        steps: Vec<StepExplanation>,
        deprecations: Vec<DeprecationNote>,
        accuracy: ComposedAccuracy,
        extent: ComposedExtentState,
        datum_notes: Vec<AmbiguityReport>,
        frame_notes: Vec<String>,
        catalog_version: Option<CatalogVersion>,
        fallback: FallbackRecord,
    ) -> Self {
        Self {
            source,
            target,
            provenance,
            steps,
            deprecations,
            accuracy,
            extent,
            datum_notes,
            frame_notes,
            catalog_version,
            fallback,
        }
    }

    /// The frame notes, one per ensemble endpoint the frame flow allowed.
    #[must_use]
    pub fn frame_notes(&self) -> &[String] {
        &self.frame_notes
    }

    /// The source endpoint.
    #[must_use]
    pub fn source(&self) -> &EndpointSummary {
        &self.source
    }

    /// The target endpoint.
    #[must_use]
    pub fn target(&self) -> &EndpointSummary {
        &self.target
    }

    /// How the pipeline came to exist.
    #[must_use]
    pub fn provenance(&self) -> PipelineProvenance {
        self.provenance
    }

    /// The steps, in order.
    #[must_use]
    pub fn steps(&self) -> &[StepExplanation] {
        &self.steps
    }

    /// The composed accuracy, breakdown retained.
    #[must_use]
    pub fn accuracy(&self) -> &ComposedAccuracy {
        &self.accuracy
    }

    /// The composed extent, when the intersection of the step extents is
    /// representable as one box. It is `None` when no step carries an
    /// extent, when a crossing extent makes the intersection more than one
    /// box, or when the extents do not overlap. The rendering
    /// distinguishes these, and the per-point area check is unaffected (it
    /// evaluates every step's own extent).
    #[must_use]
    pub fn extent(&self) -> Option<&Extent> {
        match &self.extent {
            ComposedExtentState::Single(extent) => Some(extent),
            _ => None,
        }
    }

    /// Datum notes, the ambiguity reports the pipeline's endpoints carry
    /// (an ensemble without a chosen realization). A caller-stated
    /// pipeline builds anyway, and the note rides here, in the engine's
    /// voice.
    #[must_use]
    pub fn datum_notes(&self) -> &[AmbiguityReport] {
        &self.datum_notes
    }

    /// The loaded registry catalog's version, when one is loaded. It is
    /// `None` for every pipeline this crate builds, because the core
    /// catalog versions with the crate itself.
    #[must_use]
    pub fn catalog_version(&self) -> Option<&CatalogVersion> {
        self.catalog_version.as_ref()
    }

    /// Whether any fallback was taken (always none for the pipelines this
    /// crate builds; the slot exists so a fallback can never happen
    /// unrecorded).
    #[must_use]
    pub fn fallback(&self) -> FallbackRecord {
        self.fallback
    }
}

impl fmt::Display for Explanation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "pipeline: {} ({}) to {} ({})",
            self.source.id(),
            self.source.kind(),
            self.target.id(),
            self.target.kind()
        )?;
        writeln!(f, "  provenance: {}", self.provenance)?;
        for (index, step) in self.steps.iter().enumerate() {
            write!(
                f,
                "  step {}: {} \"{}\"",
                index + 1,
                step.method(),
                step.method_name()
            )?;
            if step.is_engine_defined() {
                write!(
                    f,
                    " (engine-defined; no authority registers this operation)"
                )?;
            }
            writeln!(
                f,
                "; parameters: {}; {}",
                step.parameter_source(),
                step.accuracy().status()
            )?;
            // One fitness line per note, in the method's fixed order. A
            // reader of the explanation sees each note on its own line,
            // and a method with several notes never has one collapsed
            // into another.
            for note in step.accuracy().fitness() {
                writeln!(f, "    fitness: {note}")?;
            }
        }
        // One line per deprecated component (source, target, each step),
        // after the steps.
        for deprecation in &self.deprecations {
            writeln!(f, "  {deprecation}")?;
        }
        writeln!(f, "  accuracy: {}", self.accuracy)?;
        for spread in self.accuracy.ensemble_spreads() {
            writeln!(
                f,
                "    includes {} m: datum ensemble spread ({}, registry-stated)",
                spread.meters(),
                spread.ensemble()
            )?;
        }
        write_extent_state(f, &self.extent)?;
        if self.datum_notes.is_empty() && self.frame_notes.is_empty() {
            writeln!(f, "  datum notes: none")?;
        } else {
            writeln!(f, "  datum notes:")?;
            for note in &self.datum_notes {
                for line in note.to_string().lines() {
                    writeln!(f, "    {line}")?;
                }
            }
            for note in &self.frame_notes {
                writeln!(f, "    {note}")?;
            }
        }
        match &self.catalog_version {
            Some(version) => writeln!(f, "  catalog version: {}", version.as_str())?,
            None => writeln!(
                f,
                "  catalog version: the core catalog versions with the crate"
            )?,
        }
        write!(f, "  fallback: {}", self.fallback)
    }
}

/// The rendering of the composed extent state, one `area of use` line.
fn write_extent_state(f: &mut fmt::Formatter<'_>, extent: &ComposedExtentState) -> fmt::Result {
    match extent {
        ComposedExtentState::NoneStated => {
            writeln!(f, "  area of use: no composed extent stated")
        }
        ComposedExtentState::Single(Extent::BoundingBox(bbox)) => {
            writeln!(
                f,
                "  area of use: longitude {} to {}, latitude {} to {}",
                bbox.west_deg(),
                bbox.east_deg(),
                bbox.south_deg(),
                bbox.north_deg()
            )
        }
        // A multi-box extent renders its boxes in registry order, each in
        // the single-box form (D85).
        ComposedExtentState::Single(Extent::Boxes(boxes)) => {
            f.write_str("  area of use: ")?;
            for (index, bbox) in boxes.iter().enumerate() {
                if index > 0 {
                    f.write_str("; ")?;
                }
                write!(
                    f,
                    "longitude {} to {}, latitude {} to {}",
                    bbox.west_deg(),
                    bbox.east_deg(),
                    bbox.south_deg(),
                    bbox.north_deg()
                )?;
            }
            writeln!(f)
        }
        ComposedExtentState::NotSingleBox => {
            writeln!(
                f,
                "  area of use: not representable as a single box; each step's extent applies per point"
            )
        }
        ComposedExtentState::EmptyIntersection => {
            writeln!(
                f,
                "  area of use: the step extents do not overlap; every point is outside some step's extent"
            )
        }
    }
}
