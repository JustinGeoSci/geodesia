// src/lib.rs

//! Geodesia is a coordinate reference system (CRS) and coordinate
//! operation engine, written in safe Rust.
//!
//! It builds CRS values, composes coordinate operations into pipelines,
//! and transforms coordinates through them. Every step states its accuracy,
//! every point that cannot be transformed carries a typed reason, and every
//! pipeline can explain the operations it runs.
//!
//! # What it computes
//!
//! - Geographic/geocentric conversions (EPSG:9602).
//! - Helmert transformations: geocentric translations (EPSG:1031), Position
//!   Vector (EPSG:1033), and Coordinate Frame rotation (EPSG:1032).
//! - Mercator variant A (EPSG:9804) and the Popular Visualisation Pseudo
//!   Mercator (EPSG:1024).
//! - Transverse Mercator by the JHS formulas (EPSG:9807).
//! - Axis order, height-depth, and unit conversions.
//!
//! # Nothing is defaulted
//!
//! Axis order, axis direction, units, datum, realization, and prime
//! meridian are always stated, by the caller or by the catalog entry.
//! There is no implicit WGS 84, no implicit axis order, and no implicit
//! unit, because each of those defaults is a known source of silently
//! wrong coordinates.
//!
//! # Equality is a question, not an operator
//!
//! [`crs::Crs`] implements no `PartialEq`. "The same CRS?" has several
//! correct answers (same identity? same datum? equivalent definition?),
//! and each is asked through a named comparison that states which
//! question it answers.
//!
//! # Failures are typed
//!
//! Construction rejects invalid values with [`error::ConstructionError`], and a
//! pipeline that cannot be built correctly is refused with
//! [`method::PipelineConstructionError`]. A point that cannot be transformed is
//! a [`outcome::TransformError`] naming its reason, such as out of the method's
//! domain, outside the characterized range, or outside the area of use under
//! the strict posture. NaN and infinity are never stored and never used as
//! in-band signals.
//!
//! # Accuracy is stated
//!
//! Each step is either definitionally exact or carries a stated accuracy
//! with its source, together with the method's fitness notes
//! ([`accuracy::StepAccuracy`]). A pipeline composes its steps by
//! conservative summation and keeps the per-step breakdown.
//!
//! # Ensembles are marked
//!
//! A datum that is a datum ensemble carries that fact and its ensemble
//! accuracy in the type, and [`error::describe_datum_ambiguity`] turns an
//! ensemble-ambiguous CRS pair into a structured, printable report. The
//! engine never silently picks an ensemble member.
//!
//! # Results are identical across platforms
//!
//! Every elementary function and every exact operation comes from one
//! correctly rounded math library. A correctly rounded result is unique,
//! so the same input gives the same bits on every platform, at every
//! optimization level, and with every compiler version.
//!
//! # `no_std` with `alloc`
//!
//! The crate is `#![no_std]` and allocates through `alloc`, so it
//! compiles anywhere Rust and an allocator do; `std` appears only in
//! tests. The core catalog is validated and built at compile time, and
//! each lookup is a binary search over a sorted static table.
//!
//! # Catalog and constants
//!
//! [`catalog::core`] holds a small, independently sourced core catalog
//! (units, ellipsoids, the Greenwich prime meridian, reference frames, and
//! a small set of CRSs) with named constant accessors. A constant is an
//! accessor into the catalog itself, so the constant and the lookup for
//! the same identity return the same object and cannot drift.

#![no_std]
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used)]
#![deny(missing_docs)]
#![warn(clippy::pedantic)]

// The engine allocates (strings in errors and explanations, vectors in
// batch outcomes) but never requires an operating system. `alloc` is the
// crate's ceiling, and `std` appears only in tests.
extern crate alloc;

#[cfg(test)]
extern crate std;

pub mod accuracy;
pub mod authority;
pub mod axis;
pub mod catalog;
pub mod crs;
pub mod datum;
pub mod ellipsoid;
pub mod error;
pub mod extent;
pub(crate) mod math;
pub mod method;
mod methods;
pub mod outcome;
pub mod pipeline;
pub mod point;
pub mod prime_meridian;
pub mod provenance;
pub mod unit;

pub use accuracy::{
    AccuracySource, ComposedAccuracy, DefinitionalStatus, EnsembleSpread, FitnessNote,
    StepAccuracy, StepContribution,
};
pub use authority::{Authority, Code, ObjectId, TextCode};
pub use axis::{Axis, AxisDirection, CartesianCs, EllipsoidalCs};
pub use catalog::{
    Catalog, CatalogData, CatalogIdentity, Catalogs, Completeness, Entry, LookupError,
    RecordCatalog, RecordError, RecordKind, Status,
};
pub use crs::{
    ConversionParameter, ConversionRecord, Crs, CrsBuilder, CrsDefinition, GeographicBase,
};
pub use datum::{
    DatumSameness, EnsembleInfo, EnsembleStatus, Epoch, GeodeticDatum, GeodeticDatumBuilder,
};
pub use ellipsoid::Ellipsoid;
pub use error::{AmbiguityReport, ConstructionError, describe_datum_ambiguity};
pub use extent::{Containment, Extent, GeographicBbox};
pub use method::{
    AxisOrderConfig, FramePairMismatchDetail, GeocentricDirection, GeocentricParams,
    GeocentricTranslationsParams, HelmertSevenParams, LambertConicParams, MercatorAParams, Method,
    PipelineConstructionError, PipelineEnd, ProjectionDirection, Step, TransverseMercatorParams,
    UnitConversionParams, WebMercatorParams,
};
pub use outcome::{
    BatchError, BatchResult, BatchSummary, DegradedFlag, DegradedFlags, PointOutcome,
    TransformError,
};
pub use pipeline::{Pipeline, PipelineBuilder, TransformOptions};
pub use point::{Coord2, Coord3, CoordKind};
pub use prime_meridian::PrimeMeridian;
pub use provenance::{
    CatalogVersion, EndpointSummary, Explanation, FallbackRecord, PipelineProvenance,
    StepExplanation,
};
pub use unit::{Packing, SexagesimalError, Unit, UnitDef, UnitKind, decode_sexagesimal};
