// src/method.rs

//! Operation methods and pipeline steps.
//!
//! The method set is a **closed enum**. Dispatch is internal exhaustive
//! matching, so the compiler proves every method handled in every facility
//! (forward, inverse, accuracy, explanation), and the set is enumerable.
//! User-defined operations are deliberately unsupported, because the
//! engine characterizes what it implements and does not launder
//! third-party accuracy claims through its own vouch.
//!
//! # Method identities
//!
//! A step's method identity names who defines the operation. The axis
//! operations and the vertical unit change carry their real EPSG method
//! identities, verified against the registry. The horizontal and general
//! per-axis unit conversion carries a **GEODESIA-authority identity**,
//! because no authority registers such an operation. EPSG models unit
//! change only for the vertical axis (its horizontal unit differences live
//! inside CRS definitions), and the reference implementation's own
//! `unitconvert` is likewise an engine-defined operation. An
//! engine-defined identity exists only where no authority registers the
//! operation, never shadowing one an authority does register, and it is
//! never attributed to EPSG or anyone else.
//!
//! # The record boundary
//!
//! [`Step::from_record`] is the named, fallible boundary where a
//! [`ConversionRecord`] becomes a typed step. It is where "method not
//! implemented" lives, and where record validation happens once, at
//! construction. It has genuine success paths (the structural methods),
//! a genuine refusal path (a record naming a method the engine does not
//! implement), and a compatibility
//! path for deprecated EPSG:1069 records, whose unit-conversion scalar is
//! cross-checked against the vetted unit factors rather than trusted.

// ===========================================================================
// Methods, steps, and the ConversionRecord boundary.
//
// Every registry fact in this module is source-traced in a comment beside
// it and was verified against the EPSG registry, never
// written from memory:
//   EPSG:9843 "Axis Order Reversal (2D)"                  valid, parameter-less
//   EPSG:9844 "Axis Order Reversal (Geographic3D          valid, parameter-less
//              horizontal)"
//   EPSG:1068 "Height Depth Reversal"                     valid, parameter-less
//   EPSG:1104 "Change of Vertical Unit"                   valid, parameter-less
//   EPSG:1069 "Change of Vertical Unit"                   DEPRECATED, parameter
//              "Unit conversion scalar" (EPSG:1051)
// (epsg.org coord-operation-method pages 9843, 9844, 1068, 1104, 1069.)
// ===========================================================================

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use crate::accuracy::{AccuracySource, StepAccuracy};
use crate::authority::{Authority, Code, ObjectId};
use crate::axis::{Axis, AxisDirection};
use crate::crs::ConversionRecord;
use crate::ellipsoid::Ellipsoid;
use crate::extent::Extent;
use crate::math;
use crate::unit::{Unit, UnitKind};

// ===========================================================================
// PipelineConstructionError
// ===========================================================================

/// Which end of a pipeline failed endpoint agreement.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PipelineEnd {
    /// The source CRS end.
    Source,
    /// The target CRS end.
    Target,
}

impl fmt::Display for PipelineEnd {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PipelineEnd::Source => f.write_str("source"),
            PipelineEnd::Target => f.write_str("target"),
        }
    }
}

/// A step or pipeline failed to construct. Pipelines fail at build time,
/// never per point, and this is the construction-moment vocabulary, distinct
/// from value construction ([`crate::error::ConstructionError`]) and from
/// transform time ([`crate::outcome::TransformError`]).
///
/// Non-exhaustive: variants may be added. Treat an unrecognized variant
/// as a construction refusal.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum PipelineConstructionError {
    /// The record names a method the engine does not implement. A catalog
    /// may know operations the engine does not compute; this variant is
    /// the boundary between the two.
    MethodNotImplemented {
        /// The method identity the record names.
        method: ObjectId,
    },
    /// Adjacent steps disagree at their shared interface (arity, axis
    /// directions, or units).
    IncompatibleSteps {
        /// Position of the later step, 0-based. Its input disagrees with
        /// step `position - 1`'s output.
        position: usize,
    },
    /// The pipeline's outer interface disagrees with the stated source or
    /// target CRS.
    EndpointMismatch {
        /// Which end disagrees.
        end: PipelineEnd,
    },
    /// A parameter or configuration value is invalid for its method.
    InvalidParameter {
        /// What was invalid.
        field: &'static str,
        /// Why it was rejected.
        reason: &'static str,
    },
    /// A record omits a parameter its method requires.
    MissingParameter {
        /// The published name of the missing parameter.
        parameter: &'static str,
    },
    /// A pipeline with no steps states nothing and is refused.
    EmptyPipeline,
    /// A transformation step was built without a stated accuracy. There is
    /// no default accuracy and no unknown accuracy. The caller states a
    /// claim, or a catalog entry states its figure, or the step does not
    /// build.
    AccuracyUnstatable {
        /// The transformation method's registry name.
        method: &'static str,
    },
    /// The pipeline's frames do not match a transformation step's declared
    /// frame pair, in order. Boxed, because four identities would
    /// otherwise dominate the size of every `Result` in the construction
    /// path.
    FramePairMismatch(Box<FramePairMismatchDetail>),
    /// A defining quantity lies beyond the range over which the method's
    /// result is characterized. The input is valid and the method is
    /// mathematically defined there; what is missing is a demonstrated
    /// accuracy, and an uncharacterized result is never returned as
    /// though it had one.
    OutsideCharacterizedRange {
        /// The refusing method's identity.
        method: &'static str,
        /// The bounded quantity, by name (for the Mercator variant A
        /// series, the ellipsoid's first eccentricity).
        quantity: &'static str,
        /// The value the construction presented.
        value: f64,
        /// The largest characterized value.
        maximum: f64,
    },
    /// Strict mode refuses a pipeline built on a component the registry
    /// deprecates (D77). The deprecated definition is still exactly the
    /// one its identity names; strict work simply declines to build on
    /// it.
    DeprecatedComponent {
        /// The deprecated component's identity.
        component: ObjectId,
    },
    /// The authority marks the operation's method as not reversible, so
    /// its inverse is not computed (D86); an engine-computed inverse
    /// would be an engine-defined extension, which is a P9 decision,
    /// never a default.
    NotReversible {
        /// The operation's identity.
        operation: ObjectId,
    },
    /// The two standard parallels of a 2SP definition are equal, where the
    /// method's defining formula for the cone constant is undefined (0/0).
    EqualStandardParallels {
        /// The refusing method's identity, "EPSG:9802".
        method: &'static str,
        /// The common latitude, in degrees.
        latitude_deg: f64,
    },
}

impl fmt::Display for PipelineConstructionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PipelineConstructionError::MethodNotImplemented { method } => {
                write!(
                    f,
                    "method {method} is not implemented by this engine version"
                )
            }
            PipelineConstructionError::IncompatibleSteps { position } => write!(
                f,
                "step {position} is incompatible with the preceding step's output interface"
            ),
            PipelineConstructionError::EndpointMismatch { end } => write!(
                f,
                "the pipeline's interface disagrees with the {} CRS",
                match end {
                    PipelineEnd::Source => "source",
                    PipelineEnd::Target => "target",
                }
            ),
            PipelineConstructionError::InvalidParameter { field, reason } => {
                write!(f, "invalid parameter for {field}: {reason}")
            }
            PipelineConstructionError::MissingParameter { parameter } => {
                write!(f, "missing required parameter \"{parameter}\"")
            }
            PipelineConstructionError::EmptyPipeline => {
                f.write_str("a pipeline needs at least one step")
            }
            PipelineConstructionError::AccuracyUnstatable { method } => write!(
                f,
                "accuracy unstatable: caller-supplied {method} parameters carry no stated \
                 accuracy; state the caller's accuracy claim or use a catalog entry"
            ),
            PipelineConstructionError::FramePairMismatch(detail) => write!(
                f,
                "endpoints must match the declared frame pair in order ({} to {}); found {} to \
                 {}",
                detail.declared_source,
                detail.declared_target,
                detail.found_source,
                detail.found_target,
            ),
            PipelineConstructionError::OutsideCharacterizedRange {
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
            PipelineConstructionError::DeprecatedComponent { component } => {
                write!(f, "strict mode refuses a deprecated component: {component}")
            }
            PipelineConstructionError::NotReversible { operation } => write!(
                f,
                "the authority marks the method of {operation} as not reversible; its inverse \
                 is not computed"
            ),
            PipelineConstructionError::EqualStandardParallels {
                method,
                latitude_deg,
            } => write!(
                f,
                "the standard parallels of {method} are equal ({latitude_deg} degrees); the \
                 two-parallel definition is undefined there, and a cone tangent at one parallel \
                 is Lambert Conic Conformal (1SP), EPSG:9801"
            ),
        }
    }
}

impl core::error::Error for PipelineConstructionError {}

/// What a frame-pair mismatch found. It holds the pair a transformation
/// step declared and the frames the pipeline actually presented to it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FramePairMismatchDetail {
    /// The declared source frame.
    pub declared_source: ObjectId,
    /// The declared target frame.
    pub declared_target: ObjectId,
    /// The frame actually arriving at the step from the source side.
    pub found_source: ObjectId,
    /// The frame the pipeline's target side actually references.
    pub found_target: ObjectId,
}

// ===========================================================================
// Axis operations, the three registered configurations
// ===========================================================================

/// The structural axis operations, as a closed set of exactly the
/// configurations the EPSG registry registers. Unrepresentable beats
/// validated-away, so other permutations and direction flips cannot be
/// constructed.
///
/// Non-exhaustive: further configurations may be added. Treat an
/// unrecognized variant as a configuration you do not know how to
/// apply. Refuse, never guess an axis meaning.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum AxisOrderConfig {
    /// Swap the two axes of a 2D CRS. EPSG:9843, "Axis Order Reversal
    /// (2D)": parameter-less, reversible, any 2D CRS.
    Swap2D,
    /// Swap the two horizontal axes of a geographic 3D CRS, keeping the
    /// height. EPSG:9844, `Axis Order Reversal (Geographic3D horizontal)`:
    /// parameter-less, reversible.
    GeographicSwap3D,
    /// Reverse the positive direction of the vertical axis (height to
    /// depth or back). EPSG:1068, "Height Depth Reversal": parameter-less,
    /// reversible; source and target carry the same unit.
    HeightDepthFlip,
}

// ===========================================================================
// Helmert transformations (geocentric domain)
// ===========================================================================

/// Parameters of the geocentric-translations method (EPSG:1031). These
/// are the three translations, in meters, added to the source position
/// vector.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GeocentricTranslationsParams {
    translations_m: [f64; 3],
}

impl GeocentricTranslationsParams {
    /// Builds the parameter set. The unit is in the name, meters, always.
    #[must_use]
    pub fn new(translations_m: [f64; 3]) -> Self {
        Self { translations_m }
    }

    /// The translations, in meters.
    #[must_use]
    pub fn translations_m(&self) -> [f64; 3] {
        self.translations_m
    }

    /// The exact inverse, the negated translations.
    #[must_use]
    pub(crate) fn reversed(&self) -> Self {
        Self {
            translations_m: self.translations_m.map(core::ops::Neg::neg),
        }
    }
}

/// Parameters of the 7-parameter Helmert methods (EPSG:1033, EPSG:1032),
/// with translations in meters, rotations in arc seconds, and the scale
/// difference in parts per million, exactly as the registry states them.
/// The convention (which way a positive rotation turns) is not a
/// parameter. It is the method identity itself, which is why the two
/// conventions are two `Method` variants.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct HelmertSevenParams {
    translations_m: [f64; 3],
    rotations_arcsec: [f64; 3],
    scale_ppm: f64,
    /// Whether the step applies the exact inverse of the forward system
    /// instead of the forward formula. The declared parameters above are
    /// always the forward parameters. The inverse is a different
    /// application of the same transformation, never a different
    /// parameter set.
    reverse: bool,
}

impl HelmertSevenParams {
    /// Builds the parameter set. The units are in the names (meters, arc
    /// seconds, parts per million), always.
    #[must_use]
    pub fn new(translations_m: [f64; 3], rotations_arcsec: [f64; 3], scale_ppm: f64) -> Self {
        Self {
            translations_m,
            rotations_arcsec,
            scale_ppm,
            reverse: false,
        }
    }

    /// The translations, in meters.
    #[must_use]
    pub fn translations_m(&self) -> [f64; 3] {
        self.translations_m
    }

    /// The rotations, in arc seconds.
    #[must_use]
    pub fn rotations_arcsec(&self) -> [f64; 3] {
        self.rotations_arcsec
    }

    /// The scale difference, in parts per million.
    #[must_use]
    pub fn scale_ppm(&self) -> f64 {
        self.scale_ppm
    }

    /// The exact inverse, which applies the same declared parameters as
    /// the exact solve of the forward system. Sign reversal, the
    /// registry's stated reversal *permission*, is not used. It leaves
    /// a residual carrying translation-coupled terms first order in
    /// scale and rotation, derived in the kernel's documentation.
    #[must_use]
    pub(crate) fn reversed(&self) -> Self {
        Self {
            reverse: !self.reverse,
            ..*self
        }
    }

    /// Whether this step applies the exact inverse of the forward system.
    #[must_use]
    pub fn is_reverse(&self) -> bool {
        self.reverse
    }

    /// Whether every parameter is finite; validated at the step boundary.
    pub(crate) fn all_finite(&self) -> bool {
        self.translations_m.iter().all(|v| v.is_finite())
            && self.rotations_arcsec.iter().all(|v| v.is_finite())
            && self.scale_ppm.is_finite()
    }
}

// ===========================================================================
// Geographic/geocentric conversion
// ===========================================================================

/// Which way a map projection runs. Each EPSG projection method covers
/// both directions under one method identity; the direction is a
/// property of the step, not a different method.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProjectionDirection {
    /// Geographic longitude and latitude to projected easting and
    /// northing.
    GeographicToProjected,
    /// Projected easting and northing to geographic longitude and
    /// latitude.
    ProjectedToGeographic,
}

/// The largest first eccentricity for which the Mercator (variant A)
/// inverse series' truncation is characterized; construction refuses
/// anything larger (the constructor's comment carries the reasoning and
/// the kernel's documentation the measurement).
const VARIANT_A_CHARACTERIZED_ECCENTRICITY: f64 = 0.12;

/// Parameters of the Mercator (variant A) projection (EPSG:9804), drawn
/// from a validated ellipsoid and the conversion's defining parameters.
///
/// # The latitude of natural origin is mandatory and must be zero
///
/// The registry includes the parameter for transparency about the
/// projection origin and requires it to be zero. The natural origin of
/// this method is on the equator by definition, and the value is not
/// used in the formulas. The constructor refuses any other value rather
/// than ignoring it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MercatorAParams {
    direction: ProjectionDirection,
    semi_major_m: f64,
    /// First eccentricity e, computed once from the ellipsoid's
    /// flattening: e^2 = f (2 - f).
    eccentricity: f64,
    longitude_of_origin_deg: f64,
    scale_factor: f64,
    false_easting_m: f64,
    false_northing_m: f64,
}

impl MercatorAParams {
    /// Builds the parameter set from a validated ellipsoid and the
    /// conversion's defining parameters, in the registry's own units
    /// (degrees, unity, meters).
    ///
    /// # Errors
    ///
    /// [`PipelineConstructionError::InvalidParameter`] when the latitude
    /// of natural origin is not exactly zero, when the scale factor is
    /// not finite and strictly positive, or when any other parameter is
    /// not finite; [`PipelineConstructionError::OutsideCharacterizedRange`]
    /// when the ellipsoid's first eccentricity exceeds 0.12, the largest
    /// value for which the inverse series' truncation is characterized.
    pub fn new(
        direction: ProjectionDirection,
        ellipsoid: &Ellipsoid,
        latitude_of_origin_deg: f64,
        longitude_of_origin_deg: f64,
        scale_factor: f64,
        false_easting_m: f64,
        false_northing_m: f64,
    ) -> Result<Self, PipelineConstructionError> {
        if latitude_of_origin_deg != 0.0 {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Latitude of natural origin",
                reason: "this method's natural origin is on the equator; the registry requires \
                         the value zero",
            });
        }
        if !(scale_factor.is_finite() && scale_factor > 0.0) {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Scale factor at natural origin",
                reason: "the scale factor must be a positive finite number",
            });
        }
        if !longitude_of_origin_deg.is_finite()
            || !false_easting_m.is_finite()
            || !false_northing_m.is_finite()
        {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Mercator (variant A)",
                reason: "every parameter must be finite",
            });
        }
        let f = ellipsoid.flattening();
        let eccentricity = crate::math::exact::sqrt(f * (2.0 - f));
        // The crate's standard is sub-millimeter agreement with the
        // reference inside each method's domain. The inverse's defining
        // series carries a truncation ceiling of 0.15 e^10 rad (measured;
        // the kernel's documentation has the derivation), and 0.12 is the
        // largest round eccentricity at which that ceiling, about
        // 9.3e-11 rad or 0.6 mm on an Earth-sized ellipsoid, meets the
        // standard. Re-derive the bound from the ceiling function if the
        // standard ever changes. That the bound admits every
        // Earth ellipsoid the registry publishes is a consequence, not
        // the reason.
        if eccentricity > VARIANT_A_CHARACTERIZED_ECCENTRICITY {
            return Err(PipelineConstructionError::OutsideCharacterizedRange {
                method: "EPSG:9804",
                quantity: "eccentricity",
                value: eccentricity,
                maximum: VARIANT_A_CHARACTERIZED_ECCENTRICITY,
            });
        }
        Ok(Self {
            direction,
            semi_major_m: ellipsoid.semi_major_m(),
            eccentricity,
            longitude_of_origin_deg,
            scale_factor,
            false_easting_m,
            false_northing_m,
        })
    }

    /// Which way this step runs.
    #[must_use]
    pub fn direction(&self) -> ProjectionDirection {
        self.direction
    }

    /// The ellipsoid's semi-major axis, in meters.
    #[must_use]
    pub fn semi_major_m(&self) -> f64 {
        self.semi_major_m
    }

    /// The ellipsoid's first eccentricity e (e^2 = f (2 - f)).
    #[must_use]
    pub fn eccentricity(&self) -> f64 {
        self.eccentricity
    }

    /// The longitude of natural origin, in degrees.
    #[must_use]
    pub fn longitude_of_origin_deg(&self) -> f64 {
        self.longitude_of_origin_deg
    }

    /// The scale factor at the natural origin.
    #[must_use]
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    /// The false easting, in meters.
    #[must_use]
    pub fn false_easting_m(&self) -> f64 {
        self.false_easting_m
    }

    /// The false northing, in meters.
    #[must_use]
    pub fn false_northing_m(&self) -> f64 {
        self.false_northing_m
    }

    pub(crate) fn reversed(&self) -> Self {
        Self {
            direction: match self.direction {
                ProjectionDirection::GeographicToProjected => {
                    ProjectionDirection::ProjectedToGeographic
                }
                ProjectionDirection::ProjectedToGeographic => {
                    ProjectionDirection::GeographicToProjected
                }
            },
            ..*self
        }
    }
}

/// Parameters of the Popular Visualisation Pseudo Mercator projection
/// (EPSG:1024). The method applies the spherical Mercator formulas to
/// ellipsoidal coordinates, with the sphere radius taken as the
/// ellipsoid's semi-major axis, exactly as the registry defines it.
///
/// The latitude of natural origin is mandatory and must be zero, as for
/// Mercator (variant A).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct WebMercatorParams {
    direction: ProjectionDirection,
    /// The sphere radius, which is the ellipsoid's semi-major axis by
    /// the method's own definition.
    radius_m: f64,
    longitude_of_origin_deg: f64,
    false_easting_m: f64,
    false_northing_m: f64,
}

impl WebMercatorParams {
    /// Builds the parameter set from a validated ellipsoid and the
    /// conversion's defining parameters, in the registry's own units.
    ///
    /// # Errors
    ///
    /// [`PipelineConstructionError::InvalidParameter`] when the latitude
    /// of natural origin is not exactly zero or when any other parameter
    /// is not finite.
    pub fn new(
        direction: ProjectionDirection,
        ellipsoid: &Ellipsoid,
        latitude_of_origin_deg: f64,
        longitude_of_origin_deg: f64,
        false_easting_m: f64,
        false_northing_m: f64,
    ) -> Result<Self, PipelineConstructionError> {
        if latitude_of_origin_deg != 0.0 {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Latitude of natural origin",
                reason: "this method's natural origin is on the equator; the registry requires \
                         the value zero",
            });
        }
        if !longitude_of_origin_deg.is_finite()
            || !false_easting_m.is_finite()
            || !false_northing_m.is_finite()
        {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Popular Visualisation Pseudo Mercator",
                reason: "every parameter must be finite",
            });
        }
        Ok(Self {
            direction,
            radius_m: ellipsoid.semi_major_m(),
            longitude_of_origin_deg,
            false_easting_m,
            false_northing_m,
        })
    }

    /// Which way this step runs.
    #[must_use]
    pub fn direction(&self) -> ProjectionDirection {
        self.direction
    }

    /// The sphere radius (the ellipsoid's semi-major axis).
    #[must_use]
    pub fn radius_m(&self) -> f64 {
        self.radius_m
    }

    /// The longitude of natural origin, in degrees.
    #[must_use]
    pub fn longitude_of_origin_deg(&self) -> f64 {
        self.longitude_of_origin_deg
    }

    /// The false easting, in meters.
    #[must_use]
    pub fn false_easting_m(&self) -> f64 {
        self.false_easting_m
    }

    /// The false northing, in meters.
    #[must_use]
    pub fn false_northing_m(&self) -> f64 {
        self.false_northing_m
    }

    pub(crate) fn reversed(&self) -> Self {
        Self {
            direction: match self.direction {
                ProjectionDirection::GeographicToProjected => {
                    ProjectionDirection::ProjectedToGeographic
                }
                ProjectionDirection::ProjectedToGeographic => {
                    ProjectionDirection::GeographicToProjected
                }
            },
            ..*self
        }
    }
}

/// The largest third flattening for which the Transverse Mercator (JHS)
/// series' truncation is characterized. It is the value of n = f / (2 -
/// f) at the largest flattening whose first eccentricity stays within
/// the variant A bound of 0.12, so the two projections admit exactly
/// the same ellipsoids. The constructor's comment carries the reasoning
/// and the kernel's documentation the measurement.
const TM_CHARACTERIZED_THIRD_FLATTENING: f64 = 0.003_626_155_657_148_931_5;

/// Parameters of the Transverse Mercator projection (EPSG:9807), drawn
/// from a validated ellipsoid and the conversion's defining parameters,
/// computed with the JHS formulas of EPSG Guidance Note 7-2 exactly as
/// stated (the kernel's documentation reproduces them).
///
/// # The derived constants are fixed at construction
///
/// The third flattening n, the rectifying radius B, the meridional arc
/// to the origin MO, and the eight series coefficients are functions of
/// the ellipsoid and the latitude of origin alone; they are computed
/// once here, so every point the step touches sees the same constants
/// and the kernel stays a pure function of its parameters.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TransverseMercatorParams {
    direction: ProjectionDirection,
    semi_major_m: f64,
    /// First eccentricity e, computed once from the ellipsoid's
    /// flattening: e^2 = f (2 - f).
    eccentricity: f64,
    /// Third flattening n = f / (2 - f), the series parameter.
    third_flattening: f64,
    /// The rectifying radius B, in meters.
    rectifying_radius_m: f64,
    /// The meridional arc from the equator to the latitude of natural
    /// origin, MO, in meters.
    origin_arc_m: f64,
    /// The forward series coefficients h1 through h4.
    forward_coefficients: [f64; 4],
    /// The reverse series coefficients h1' through h4'.
    reverse_coefficients: [f64; 4],
    latitude_of_origin_deg: f64,
    longitude_of_origin_deg: f64,
    scale_factor: f64,
    false_easting_m: f64,
    false_northing_m: f64,
}

impl TransverseMercatorParams {
    /// Builds the parameter set from a validated ellipsoid and the
    /// conversion's defining parameters, in the registry's own units
    /// (degrees, unity, meters). The latitude of natural origin may be
    /// any latitude on the ellipsoid, the poles included (the registry's
    /// Gauss-Krueger zones for Argentina place it at the south pole).
    ///
    /// # A national grid or a UTM zone is this method with its parameters
    ///
    /// UTM zone N (northern hemisphere) is Transverse Mercator with
    /// latitude of origin 0, longitude of origin `6 N - 183` degrees,
    /// scale 0.9996, false easting 500000 m, false northing 0. The
    /// example builds the British National Grid (origin 49 N,
    /// 2 W, scale 0.9996012717, false easting 400000 m, false northing
    /// -100000 m, on Airy 1830) and projects the worked example of EPSG
    /// Guidance Note 7-2: 50 30 N, 0 30 E, to 577274.99 E, 69740.50 N,
    /// printed to 0.01 m.
    ///
    /// ```
    /// use geodesia::catalog::core as cat;
    /// use geodesia::point::Coord2;
    /// use geodesia::{
    ///     Authority, Axis, AxisDirection, CartesianCs, Code, ConversionRecord, Crs, Ellipsoid,
    ///     EllipsoidalCs, GeodeticDatum, Method, ObjectId, Pipeline, ProjectionDirection, Step,
    ///     TransformOptions, TransverseMercatorParams,
    /// };
    ///
    /// fn id(code: &str) -> ObjectId {
    ///     let authority = Authority::custom("EXAMPLE").expect("valid authority");
    ///     ObjectId::new(authority, Code::text(code).expect("valid code"))
    /// }
    /// let lon_lat = || {
    ///     vec![
    ///         Axis::new(AxisDirection::East, cat::degree().clone()),
    ///         Axis::new(AxisDirection::North, cat::degree().clone()),
    ///     ]
    /// };
    /// let east_north = vec![
    ///     Axis::new(AxisDirection::East, cat::meter().clone()),
    ///     Axis::new(AxisDirection::North, cat::meter().clone()),
    /// ];
    /// // Airy 1830, as the worked example states it.
    /// let airy = Ellipsoid::from_inverse_flattening(id("airy-1830"), 6_377_563.396, 299.324_964_6)
    ///     .expect("valid ellipsoid");
    /// let datum = GeodeticDatum::new(id("osgb36"), airy.clone(), cat::greenwich().clone())
    ///     .build()
    ///     .expect("valid datum");
    /// let source = Crs::geographic(
    ///     id("osgb36-lon-lat"),
    ///     datum.clone(),
    ///     EllipsoidalCs::new(lon_lat()).expect("valid CS"),
    /// )
    /// .build()
    /// .expect("valid CRS");
    /// let base = geodesia::GeographicBase::new(
    ///     id("osgb36-base"),
    ///     datum,
    ///     EllipsoidalCs::new(lon_lat()).expect("valid CS"),
    /// );
    /// let target = Crs::projected(
    ///     id("british-national-grid"),
    ///     base,
    ///     ConversionRecord::new(ObjectId::epsg(9807), vec![]),
    ///     CartesianCs::new(east_north).expect("valid CS"),
    /// )
    /// .build()
    /// .expect("valid CRS");
    /// // The British National Grid: origin 49 N, 2 W.
    /// let params = TransverseMercatorParams::new(
    ///     ProjectionDirection::GeographicToProjected,
    ///     &airy,
    ///     49.0,
    ///     -2.0,
    ///     0.999_601_271_7,
    ///     400_000.0,
    ///     -100_000.0,
    /// )
    /// .expect("valid parameters");
    /// let step = Step::new(Method::TransverseMercator(params), lon_lat(), None).expect("valid step");
    /// let grid = Pipeline::builder(&source, &target)
    ///     .step(step)
    ///     .build()
    ///     .expect("valid pipeline");
    /// let outcomes = grid
    ///     .transform_2d(&[Coord2 { x: 0.5, y: 50.5 }], &TransformOptions::new())
    ///     .expect("transform runs")
    ///     .into_outcomes();
    /// let projected = outcomes[0].transformed().expect("in domain");
    /// assert!((projected.x - 577_274.99).abs() <= 0.01);
    /// assert!((projected.y - 69_740.50).abs() <= 0.01);
    /// ```
    ///
    /// # Errors
    ///
    /// [`PipelineConstructionError::InvalidParameter`] when the latitude
    /// of natural origin is not a latitude (outside -90 to 90 degrees or
    /// not finite), when the scale factor is not finite and strictly
    /// positive, or when any other parameter is not finite;
    /// [`PipelineConstructionError::OutsideCharacterizedRange`] when the
    /// ellipsoid's third flattening exceeds the characterized bound.
    pub fn new(
        direction: ProjectionDirection,
        ellipsoid: &Ellipsoid,
        latitude_of_origin_deg: f64,
        longitude_of_origin_deg: f64,
        scale_factor: f64,
        false_easting_m: f64,
        false_northing_m: f64,
    ) -> Result<Self, PipelineConstructionError> {
        if !(latitude_of_origin_deg.is_finite()
            && crate::math::exact::fabs(latitude_of_origin_deg) <= 90.0)
        {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Latitude of natural origin",
                reason: "the latitude of natural origin must lie between -90 and 90 degrees \
                         inclusive",
            });
        }
        if !(scale_factor.is_finite() && scale_factor > 0.0) {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Scale factor at natural origin",
                reason: "the scale factor must be a positive finite number",
            });
        }
        if !longitude_of_origin_deg.is_finite()
            || !false_easting_m.is_finite()
            || !false_northing_m.is_finite()
        {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Transverse Mercator",
                reason: "every parameter must be finite",
            });
        }
        let f = ellipsoid.flattening();
        let third_flattening = f / (2.0 - f);
        // The JHS series is fourth order in n, and its truncation is
        // characterized (against the anchored exact reference; the
        // kernel's documentation has the sweep) only up to the bound.
        // The bound is the third flattening of the largest-flattening
        // ellipsoid variant A admits, so the two projections accept
        // exactly the same ellipsoids. This means n here and e there
        // are the same cut through the set of flattenings, pinned at
        // the same edge.
        if third_flattening > TM_CHARACTERIZED_THIRD_FLATTENING {
            return Err(PipelineConstructionError::OutsideCharacterizedRange {
                method: "EPSG:9807",
                quantity: "third flattening",
                value: third_flattening,
                maximum: TM_CHARACTERIZED_THIRD_FLATTENING,
            });
        }
        let eccentricity = crate::math::exact::sqrt(f * (2.0 - f));
        let forward_coefficients = jhs_forward_coefficients(third_flattening);
        let reverse_coefficients = jhs_reverse_coefficients(third_flattening);
        let rectifying_radius_m =
            jhs_rectifying_radius_m(ellipsoid.semi_major_m(), third_flattening);
        let origin_arc_m = jhs_origin_arc_m(
            latitude_of_origin_deg,
            eccentricity,
            rectifying_radius_m,
            &forward_coefficients,
        );
        Ok(Self {
            direction,
            semi_major_m: ellipsoid.semi_major_m(),
            eccentricity,
            third_flattening,
            rectifying_radius_m,
            origin_arc_m,
            forward_coefficients,
            reverse_coefficients,
            latitude_of_origin_deg,
            longitude_of_origin_deg,
            scale_factor,
            false_easting_m,
            false_northing_m,
        })
    }

    /// Which way this step runs.
    #[must_use]
    pub fn direction(&self) -> ProjectionDirection {
        self.direction
    }

    /// The ellipsoid's semi-major axis, in meters.
    #[must_use]
    pub fn semi_major_m(&self) -> f64 {
        self.semi_major_m
    }

    /// The ellipsoid's first eccentricity e (e^2 = f (2 - f)).
    #[must_use]
    pub fn eccentricity(&self) -> f64 {
        self.eccentricity
    }

    /// The ellipsoid's third flattening n = f / (2 - f).
    #[must_use]
    pub fn third_flattening(&self) -> f64 {
        self.third_flattening
    }

    /// The rectifying radius B, in meters.
    #[must_use]
    pub fn rectifying_radius_m(&self) -> f64 {
        self.rectifying_radius_m
    }

    /// The meridional arc from the equator to the latitude of natural
    /// origin, MO, in meters.
    #[must_use]
    pub fn origin_arc_m(&self) -> f64 {
        self.origin_arc_m
    }

    /// The latitude of natural origin, in degrees.
    #[must_use]
    pub fn latitude_of_origin_deg(&self) -> f64 {
        self.latitude_of_origin_deg
    }

    /// The longitude of natural origin, in degrees.
    #[must_use]
    pub fn longitude_of_origin_deg(&self) -> f64 {
        self.longitude_of_origin_deg
    }

    /// The scale factor at the natural origin.
    #[must_use]
    pub fn scale_factor(&self) -> f64 {
        self.scale_factor
    }

    /// The false easting, in meters.
    #[must_use]
    pub fn false_easting_m(&self) -> f64 {
        self.false_easting_m
    }

    /// The false northing, in meters.
    #[must_use]
    pub fn false_northing_m(&self) -> f64 {
        self.false_northing_m
    }

    /// The forward series coefficients h1 through h4.
    pub(crate) fn forward_coefficients(&self) -> [f64; 4] {
        self.forward_coefficients
    }

    /// The reverse series coefficients h1' through h4'.
    pub(crate) fn reverse_coefficients(&self) -> [f64; 4] {
        self.reverse_coefficients
    }

    pub(crate) fn reversed(&self) -> Self {
        Self {
            direction: match self.direction {
                ProjectionDirection::GeographicToProjected => {
                    ProjectionDirection::ProjectedToGeographic
                }
                ProjectionDirection::ProjectedToGeographic => {
                    ProjectionDirection::GeographicToProjected
                }
            },
            ..*self
        }
    }
}

/// The forward coefficients h1 through h4, verbatim from the note,
/// evaluated in Horner form per power of n.
fn jhs_forward_coefficients(n: f64) -> [f64; 4] {
    let n2 = n * n;
    let n3 = n2 * n;
    let n4 = n2 * n2;
    [
        n / 2.0 - (2.0 / 3.0) * n2 + (5.0 / 16.0) * n3 + (41.0 / 180.0) * n4,
        (13.0 / 48.0) * n2 - (3.0 / 5.0) * n3 + (557.0 / 1440.0) * n4,
        (61.0 / 240.0) * n3 - (103.0 / 140.0) * n4,
        (49_561.0 / 161_280.0) * n4,
    ]
}

/// The reverse coefficients h1' through h4', verbatim from the note.
fn jhs_reverse_coefficients(n: f64) -> [f64; 4] {
    let n2 = n * n;
    let n3 = n2 * n;
    let n4 = n2 * n2;
    [
        n / 2.0 - (2.0 / 3.0) * n2 + (37.0 / 96.0) * n3 - (1.0 / 360.0) * n4,
        (1.0 / 48.0) * n2 + (1.0 / 15.0) * n3 - (437.0 / 1440.0) * n4,
        (17.0 / 480.0) * n3 - (37.0 / 840.0) * n4,
        (4397.0 / 161_280.0) * n4,
    ]
}

/// The rectifying radius B = [a / (1 + n)] (1 + n^2/4 + n^4/64),
/// verbatim from the note.
fn jhs_rectifying_radius_m(semi_major_m: f64, n: f64) -> f64 {
    let n2 = n * n;
    (semi_major_m / (1.0 + n)) * (1.0 + n2 / 4.0 + n2 * n2 / 64.0)
}

/// The meridional arc from the equator to the latitude of natural
/// origin, MO, by the note's own flow. It is zero at the equator and
/// otherwise the series at the origin's conformal latitude.
///
/// # The poles need no special case
///
/// The note states MO = B pi/2 at either pole as a special case. The
/// series route returns that value bit for bit there. At the rounded
/// pi/2, tan is about 1.6e16, so atan(sinh QO) rounds to pi/2 exactly and
/// every sine term of the series vanishes below half an ulp of the arc.
/// A sweep over the whole admitted range of third flattenings and
/// semi-major axes from 1 m to 1e9 m, at both poles, found no difference
/// in 240,000 cases, and the tests assert the exact value at both poles.
///
/// The note also remarks that within about 2 arc seconds of a pole the
/// tangent in QO loses accuracy. In f64 the loss stays under 0.01 mm
/// (measured against the exact meridian arc for origins 2 arc seconds
/// from a pole), so no alternative arc formula is needed, and none other
/// than the JHS statement is computed.
// The equator comparison is exact-value dispatch: 0 exactly returns 0,
// as the note states; every other latitude computes the series.
#[allow(clippy::float_cmp)]
fn jhs_origin_arc_m(
    latitude_of_origin_deg: f64,
    eccentricity: f64,
    rectifying_radius_m: f64,
    forward_coefficients: &[f64; 4],
) -> f64 {
    if latitude_of_origin_deg == 0.0 {
        return 0.0;
    }
    let lat0 = latitude_of_origin_deg.to_radians();
    // The shared isometric-latitude evaluation (the kernels' Q), at the
    // origin latitude. The caller validated the latitude into [-90, 90];
    // at the poles the series lands on B pi/2 exactly (see above).
    let q0 = crate::methods::isometric_from_trig(math::tan(lat0), math::sin(lat0), eccentricity);
    // The note simplifies the generic flow at the origin. With eta = 0,
    // the conformal latitude is xi00 = beta0 = atan(sinh QO).
    let xi00 = math::atan(math::sinh(q0));
    let [h1, h2, h3, h4] = *forward_coefficients;
    let xi0 = xi00
        + h1 * math::sin(2.0 * xi00)
        + h2 * math::sin(4.0 * xi00)
        + h3 * math::sin(6.0 * xi00)
        + h4 * math::sin(8.0 * xi00);
    rectifying_radius_m * xi0
}

// ===========================================================================
// Lambert Conic Conformal parameters
// ===========================================================================

/// Which parameter layout a Lambert Conic Conformal definition uses. The
/// layout is the method identity (9802 against 9801); the kernel never
/// branches on it, because both reduce to the same constants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LambertLayout {
    /// Two standard parallels, EPSG:9802.
    TwoStandardParallels,
    /// One standard parallel at the natural origin, EPSG:9801.
    OneStandardParallel,
}

/// Parameters of the Lambert Conic Conformal projection, two standard
/// parallels (EPSG:9802) or one (EPSG:9801), computed once from a
/// validated ellipsoid and the conversion's defining parameters.
///
/// # Both layouts reduce to one set of kernel constants
///
/// Construction folds either layout into the cone constant n, a signed
/// reference radius, the reference isometric latitude, and the grid
/// reference (E, N, longitude); the kernel is one function of those
/// constants (the kernel's documentation carries the identity). A
/// definition centered in the southern hemisphere carries negative n and
/// a negative radius, the note's own convention.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LambertConicParams {
    direction: ProjectionDirection,
    semi_major_m: f64,
    /// First eccentricity e, computed once from the ellipsoid's
    /// flattening: e^2 = f (2 - f).
    eccentricity: f64,
    /// First eccentricity squared, e^2 = f (2 - f).
    eccentricity_squared: f64,
    /// The cone constant n, in (-1, 1) excluding 0; negative for a
    /// southern cone.
    cone_constant: f64,
    /// The kernel's reference radius, in meters, with n's sign: the
    /// false origin's radius, or the defining parallel's when the false
    /// origin is the cone's apex.
    reference_radius_m: f64,
    /// The isometric latitude of the reference parallel (the false or
    /// natural origin's, or the first standard parallel's at an apex
    /// origin).
    reference_psi: f64,
    /// The longitude the grid is centered on, in degrees.
    reference_longitude_deg: f64,
    /// The grid easting of the reference origin, in meters.
    reference_easting_m: f64,
    /// The grid northing of the reference origin, in meters.
    reference_northing_m: f64,
    /// Whether the false origin sits at the cone's apex, where its
    /// radius is exactly zero and the reference moves to the defining
    /// parallel.
    origin_at_apex: bool,
    /// The parameter layout this definition used.
    layout: LambertLayout,
}

impl LambertConicParams {
    /// EPSG:9802. Arguments in the registry's parameter order: latitude
    /// and longitude of false origin (8821, 8822), latitudes of the 1st
    /// and 2nd standard parallels (8823, 8824), easting and northing at
    /// false origin (8826, 8827).
    ///
    /// # Errors
    ///
    /// [`PipelineConstructionError::InvalidParameter`] when a latitude
    /// parameter is not a latitude (outside -90 to 90 degrees or not
    /// finite), when a standard parallel or the false origin lies where
    /// the cone degenerates (a parallel at a pole, parallels of opposite
    /// sign making n zero, the false origin at the pole beyond the
    /// apex), or when any other parameter is not finite;
    /// [`PipelineConstructionError::EqualStandardParallels`] when the two
    /// standard parallels are equal, where the two-parallel cone constant
    /// is undefined;
    /// [`PipelineConstructionError::OutsideCharacterizedRange`] when the
    /// ellipsoid's first eccentricity exceeds 0.12, the shared
    /// characterized edge.
    // The degeneracy comparisons are exact-value dispatch. The stated
    // parameters decide, with no tolerance.
    #[allow(clippy::too_many_arguments)] // the method's six parameters plus direction and ellipsoid
    #[allow(clippy::float_cmp)]
    pub fn two_standard_parallels(
        direction: ProjectionDirection,
        ellipsoid: &Ellipsoid,
        latitude_of_false_origin_deg: f64,
        longitude_of_false_origin_deg: f64,
        latitude_of_first_parallel_deg: f64,
        latitude_of_second_parallel_deg: f64,
        easting_at_false_origin_m: f64,
        northing_at_false_origin_m: f64,
    ) -> Result<Self, PipelineConstructionError> {
        require_latitude(
            latitude_of_false_origin_deg,
            "Latitude of false origin",
            "the latitude of false origin must lie between -90 and 90 degrees inclusive",
        )?;
        require_latitude(
            latitude_of_first_parallel_deg,
            "Latitude of 1st standard parallel",
            "a standard parallel must lie between -90 and 90 degrees inclusive",
        )?;
        require_latitude(
            latitude_of_second_parallel_deg,
            "Latitude of 2nd standard parallel",
            "a standard parallel must lie between -90 and 90 degrees inclusive",
        )?;
        if !longitude_of_false_origin_deg.is_finite()
            || !easting_at_false_origin_m.is_finite()
            || !northing_at_false_origin_m.is_finite()
        {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Lambert Conic Conformal (2SP)",
                reason: "every parameter must be finite",
            });
        }
        // The degeneracies, decided exactly on the stated parameters
        // (D48, D75), most specific first: a parallel at a pole flattens
        // the cone into a plane whatever else holds, so it wins over the
        // equal-parallels refusal (whose message recommends 1SP, itself
        // refused at a pole); equal parallels next; then the
        // antisymmetric pair, whose cone constant is zero.
        if crate::math::exact::fabs(latitude_of_first_parallel_deg) == 90.0
            || crate::math::exact::fabs(latitude_of_second_parallel_deg) == 90.0
        {
            return Err(PipelineConstructionError::InvalidParameter {
                field: if crate::math::exact::fabs(latitude_of_first_parallel_deg) == 90.0 {
                    "Latitude of 1st standard parallel"
                } else {
                    "Latitude of 2nd standard parallel"
                },
                reason: "a standard parallel at a pole flattens the cone into a plane, where \
                         the conic formulas are not defined",
            });
        }
        if latitude_of_first_parallel_deg == latitude_of_second_parallel_deg {
            return Err(PipelineConstructionError::EqualStandardParallels {
                method: "EPSG:9802",
                latitude_deg: latitude_of_first_parallel_deg,
            });
        }
        if latitude_of_first_parallel_deg == -latitude_of_second_parallel_deg {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Latitude of 2nd standard parallel",
                reason: "the cone degenerates to a cylinder (n = 0), where the conic formulas \
                         are not defined",
            });
        }
        let eccentricity = characterized_eccentricity(ellipsoid, "EPSG:9802")?;
        // The cancellation-free cone constant (D87); the identities and
        // the measurement live at the kernel's `cone_constant_two_parallels`.
        let cone_constant = crate::methods::lcc::cone_constant_two_parallels(
            latitude_of_first_parallel_deg,
            latitude_of_second_parallel_deg,
            eccentricity,
        );
        let apex_pole_deg = crate::math::exact::copysign(90.0, cone_constant);
        if latitude_of_false_origin_deg == -apex_pole_deg {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Latitude of false origin",
                reason: "the false origin lies at the pole beyond the cone's apex, where the \
                         projection is not defined",
            });
        }
        let parallel_radius_m = crate::methods::lcc::parallel_radius_m(
            ellipsoid.semi_major_m(),
            1.0,
            latitude_of_first_parallel_deg,
            eccentricity,
            cone_constant,
        );
        let parallel_psi =
            crate::methods::mercator::isometric_psi(latitude_of_first_parallel_deg, eccentricity);
        // The reference: the false origin's radius and isometric
        // latitude, except at the apex pole, where the radius is exactly
        // zero and the defining parallel carries the reference instead
        // (the kernel's documentation has the identity).
        let origin_at_apex = latitude_of_false_origin_deg == apex_pole_deg;
        let (reference_radius_m, reference_psi) = if origin_at_apex {
            (parallel_radius_m, parallel_psi)
        } else {
            let origin_psi =
                crate::methods::mercator::isometric_psi(latitude_of_false_origin_deg, eccentricity);
            (
                parallel_radius_m * crate::math::exp(-cone_constant * (origin_psi - parallel_psi)),
                origin_psi,
            )
        };
        let f = ellipsoid.flattening();
        Ok(Self {
            direction,
            semi_major_m: ellipsoid.semi_major_m(),
            eccentricity,
            eccentricity_squared: f * (2.0 - f),
            cone_constant,
            reference_radius_m,
            reference_psi,
            reference_longitude_deg: longitude_of_false_origin_deg,
            reference_easting_m: easting_at_false_origin_m,
            reference_northing_m: northing_at_false_origin_m,
            origin_at_apex,
            layout: LambertLayout::TwoStandardParallels,
        })
    }

    /// EPSG:9801. Latitude and longitude of natural origin (8801, 8802),
    /// scale factor at natural origin (8805), false easting and false
    /// northing (8806, 8807): the order of `TransverseMercatorParams::new`.
    ///
    /// # Errors
    ///
    /// [`PipelineConstructionError::InvalidParameter`] when the latitude
    /// of natural origin is not a latitude (outside -90 to 90 degrees or
    /// not finite) or lies where the cone degenerates (the equator makes
    /// n zero, a pole flattens the cone into a plane), when the scale
    /// factor is not finite and strictly positive, or when any other
    /// parameter is not finite;
    /// [`PipelineConstructionError::OutsideCharacterizedRange`] when the
    /// ellipsoid's first eccentricity exceeds 0.12, the shared
    /// characterized edge.
    /// The degeneracy comparisons are exact-value dispatch, intended. The
    /// stated parameters decide, with no tolerance.
    #[allow(clippy::float_cmp)]
    pub fn one_standard_parallel(
        direction: ProjectionDirection,
        ellipsoid: &Ellipsoid,
        latitude_of_natural_origin_deg: f64,
        longitude_of_natural_origin_deg: f64,
        scale_factor: f64,
        false_easting_m: f64,
        false_northing_m: f64,
    ) -> Result<Self, PipelineConstructionError> {
        require_latitude(
            latitude_of_natural_origin_deg,
            "Latitude of natural origin",
            "the latitude of natural origin must lie between -90 and 90 degrees inclusive",
        )?;
        if !(scale_factor.is_finite() && scale_factor > 0.0) {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Scale factor at natural origin",
                reason: "the scale factor must be a positive finite number",
            });
        }
        if !longitude_of_natural_origin_deg.is_finite()
            || !false_easting_m.is_finite()
            || !false_northing_m.is_finite()
        {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Lambert Conic Conformal (1SP)",
                reason: "every parameter must be finite",
            });
        }
        // The degeneracies (D48, D75). A pole flattens the tangent cone
        // into a plane, and the equator unrolls it into a cylinder
        // (n = sin 0 = 0).
        if crate::math::exact::fabs(latitude_of_natural_origin_deg) == 90.0 {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Latitude of natural origin",
                reason: "a standard parallel at a pole flattens the cone into a plane, where \
                         the conic formulas are not defined",
            });
        }
        if latitude_of_natural_origin_deg == 0.0 {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Latitude of natural origin",
                reason: "the cone degenerates to a cylinder (n = 0), where the conic formulas \
                         are not defined",
            });
        }
        let eccentricity = characterized_eccentricity(ellipsoid, "EPSG:9801")?;
        // The note's own cone constant for the tangent cone, n = sin of
        // the latitude of natural origin.
        let cone_constant = math::sin(latitude_of_natural_origin_deg.to_radians());
        let reference_radius_m = crate::methods::lcc::parallel_radius_m(
            ellipsoid.semi_major_m(),
            scale_factor,
            latitude_of_natural_origin_deg,
            eccentricity,
            cone_constant,
        );
        let reference_psi =
            crate::methods::mercator::isometric_psi(latitude_of_natural_origin_deg, eccentricity);
        let f = ellipsoid.flattening();
        Ok(Self {
            direction,
            semi_major_m: ellipsoid.semi_major_m(),
            eccentricity,
            eccentricity_squared: f * (2.0 - f),
            cone_constant,
            reference_radius_m,
            reference_psi,
            reference_longitude_deg: longitude_of_natural_origin_deg,
            reference_easting_m: false_easting_m,
            reference_northing_m: false_northing_m,
            origin_at_apex: false,
            layout: LambertLayout::OneStandardParallel,
        })
    }

    /// Which way this step runs.
    pub(crate) fn direction(&self) -> ProjectionDirection {
        self.direction
    }

    /// The ellipsoid's first eccentricity e (e^2 = f (2 - f)).
    pub(crate) fn eccentricity(&self) -> f64 {
        self.eccentricity
    }

    /// The cone constant n, with the southern cone's negative sign.
    pub(crate) fn cone_constant(&self) -> f64 {
        self.cone_constant
    }

    /// The sign of the cone constant, as the apex pole's sign and the
    /// note's atan2 sign rule (sigma).
    pub(crate) fn apex_sign(&self) -> f64 {
        crate::math::exact::copysign(1.0, self.cone_constant)
    }

    /// The kernel's reference radius, in meters, with n's sign.
    pub(crate) fn reference_radius_m(&self) -> f64 {
        self.reference_radius_m
    }

    /// The isometric latitude of the reference parallel.
    pub(crate) fn reference_psi(&self) -> f64 {
        self.reference_psi
    }

    /// The longitude the grid is centered on, in degrees.
    pub(crate) fn reference_longitude_deg(&self) -> f64 {
        self.reference_longitude_deg
    }

    /// The grid easting of the reference origin, in meters.
    pub(crate) fn reference_easting_m(&self) -> f64 {
        self.reference_easting_m
    }

    /// The grid northing of the reference origin, in meters.
    pub(crate) fn reference_northing_m(&self) -> f64 {
        self.reference_northing_m
    }

    /// Whether the false origin sits at the cone's apex.
    pub(crate) fn origin_at_apex(&self) -> bool {
        self.origin_at_apex
    }

    pub(crate) fn reversed(&self) -> Self {
        Self {
            direction: match self.direction {
                ProjectionDirection::GeographicToProjected => {
                    ProjectionDirection::ProjectedToGeographic
                }
                ProjectionDirection::ProjectedToGeographic => {
                    ProjectionDirection::GeographicToProjected
                }
            },
            ..*self
        }
    }
}

/// A finite latitude within [-90, 90] degrees, refused with its
/// parameter's own field and reason otherwise.
fn require_latitude(
    value_deg: f64,
    field: &'static str,
    reason: &'static str,
) -> Result<(), PipelineConstructionError> {
    if value_deg.is_finite() && crate::math::exact::fabs(value_deg) <= 90.0 {
        Ok(())
    } else {
        Err(PipelineConstructionError::InvalidParameter { field, reason })
    }
}

/// The shared characterized-eccentricity bound (D78). The Lambert Conic
/// Conformal layouts admit exactly the ellipsoids Mercator variant A and
/// the Transverse Mercator admit, pinned at the same representable edge,
/// 0.12 in the first eccentricity. The agreement sweep against the
/// 250-bit reference covers the admitted class to this endpoint
/// (the reference suite); beyond it no accuracy is demonstrated, and an
/// uncharacterized result is never returned as though it had one.
fn characterized_eccentricity(
    ellipsoid: &Ellipsoid,
    method: &'static str,
) -> Result<f64, PipelineConstructionError> {
    let f = ellipsoid.flattening();
    let eccentricity = crate::math::exact::sqrt(f * (2.0 - f));
    if eccentricity > VARIANT_A_CHARACTERIZED_ECCENTRICITY {
        return Err(PipelineConstructionError::OutsideCharacterizedRange {
            method,
            quantity: "eccentricity",
            value: eccentricity,
            maximum: VARIANT_A_CHARACTERIZED_ECCENTRICITY,
        });
    }
    Ok(eccentricity)
}

/// Which way the geographic/geocentric conversion runs. EPSG:9602 covers
/// both directions under one method identity; the direction is a property
/// of the step, not a different method.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GeocentricDirection {
    /// Geographic (longitude, latitude, ellipsoidal height) to geocentric
    /// (X, Y, Z).
    GeographicToGeocentric,
    /// Geocentric (X, Y, Z) to geographic (longitude, latitude,
    /// ellipsoidal height).
    GeocentricToGeographic,
}

/// Parameters of the geographic/geocentric conversion, which are the
/// ellipsoid, drawn from the endpoint datum at step construction, and the
/// direction.
///
/// # The ellipsoid is carried by value, from the datum
///
/// EPSG:9602 is a parameter-less method in the registry because the
/// registry resolves the ellipsoid through the CRS. Here the step carries
/// the resolved semi-major axis and eccentricity so the kernel is a pure
/// function of its parameters; the construction path guarantees they came
/// from a validated ellipsoid, never from loose numbers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GeocentricParams {
    direction: GeocentricDirection,
    semi_major_m: f64,
    /// First eccentricity squared, e^2 = f (2 - f), computed once from
    /// the ellipsoid's flattening.
    eccentricity_squared: f64,
    /// The ellipsoid's inverse flattening where it states one (a sphere
    /// does not); carried for reference renderings, unused by the kernel.
    inverse_flattening: Option<f64>,
}

impl GeocentricParams {
    /// Draws the conversion parameters from a validated ellipsoid.
    #[must_use]
    pub fn new(direction: GeocentricDirection, ellipsoid: &Ellipsoid) -> Self {
        let f = ellipsoid.flattening();
        Self {
            direction,
            semi_major_m: ellipsoid.semi_major_m(),
            eccentricity_squared: f * (2.0 - f),
            inverse_flattening: ellipsoid.inverse_flattening(),
        }
    }

    /// The direction this step runs.
    #[must_use]
    pub fn direction(&self) -> GeocentricDirection {
        self.direction
    }

    /// The ellipsoid's semi-major axis, in meters.
    #[must_use]
    pub fn semi_major_m(&self) -> f64 {
        self.semi_major_m
    }

    /// First eccentricity squared.
    #[must_use]
    pub fn eccentricity_squared(&self) -> f64 {
        self.eccentricity_squared
    }

    /// The ellipsoid's inverse flattening, where it states one.
    #[must_use]
    pub fn inverse_flattening(&self) -> Option<f64> {
        self.inverse_flattening
    }

    /// The same conversion, opposite direction.
    #[must_use]
    pub(crate) fn reversed(&self) -> Self {
        let direction = match self.direction {
            GeocentricDirection::GeographicToGeocentric => {
                GeocentricDirection::GeocentricToGeographic
            }
            GeocentricDirection::GeocentricToGeographic => {
                GeocentricDirection::GeographicToGeocentric
            }
        };
        Self { direction, ..*self }
    }
}

// ===========================================================================
// Unit conversion
// ===========================================================================

/// Per-axis unit conversion, a vetted `(from, to)` [`Unit`] pair for each
/// axis, in axis order. Conversion factors come from the unit values,
/// never from raw floating-point literals.
#[derive(Clone, PartialEq, Debug)]
pub struct UnitConversionParams {
    pairs: Vec<(Unit, Unit)>,
}

impl UnitConversionParams {
    /// Builds the per-axis pairs. Each pair must convert within one unit
    /// kind (angular to angular, linear to linear); a pair of identical
    /// units is the identity conversion, factor exactly one, and is
    /// permitted.
    ///
    /// # Errors
    ///
    /// [`PipelineConstructionError::InvalidParameter`] when there are not
    /// 2 or 3 pairs, or a pair crosses unit kinds.
    pub fn new(pairs: Vec<(Unit, Unit)>) -> Result<Self, PipelineConstructionError> {
        if pairs.len() < 2 || pairs.len() > 3 {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "unit conversion pairs",
                reason: "exactly 2 or 3 per-axis pairs are required",
            });
        }
        if pairs.iter().any(|(from, to)| from.kind() != to.kind()) {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "unit conversion pair",
                reason: "a pair must convert within one unit kind",
            });
        }
        Ok(Self { pairs })
    }

    /// The per-axis pairs, in axis order.
    #[must_use]
    pub fn pairs(&self) -> &[(Unit, Unit)] {
        &self.pairs
    }

    /// Whether this is the configuration the registry registers for
    /// EPSG:1104: three axes, the horizontal pairs identities, the
    /// vertical pair changing a linear unit.
    fn is_registered_vertical(&self, input_axes: &[Axis]) -> bool {
        self.pairs.len() == 3
            && input_axes.len() == 3
            && matches!(
                input_axes[2].direction(),
                AxisDirection::Up | AxisDirection::Down
            )
            && self.pairs[..2].iter().all(|(from, to)| from == to)
            && self.pairs[2].0 != self.pairs[2].1
            && self.pairs[2].0.kind() == UnitKind::Linear
    }
}

// ===========================================================================
// Method
// ===========================================================================

/// An operation method the engine implements, with its typed, validated
/// parameters. A closed set (module documentation).
///
/// Non-exhaustive publicly; treat an unrecognized variant as a method you
/// cannot apply.
#[derive(Clone, PartialEq, Debug)]
#[non_exhaustive]
pub enum Method {
    /// One of the registered structural axis operations.
    AxisOrderChange(AxisOrderConfig),
    /// Per-axis unit conversion.
    UnitConversion(UnitConversionParams),
    /// Geographic/geocentric conversion (EPSG:9602), either direction.
    GeographicGeocentric(GeocentricParams),
    /// Geocentric translations, geocentric domain (EPSG:1031).
    GeocentricTranslations(GeocentricTranslationsParams),
    /// Position Vector transformation, geocentric domain (EPSG:1033).
    PositionVectorTransformation(HelmertSevenParams),
    /// Coordinate Frame rotation, geocentric domain (EPSG:1032).
    CoordinateFrameRotation(HelmertSevenParams),
    /// Mercator (variant A) projection (EPSG:9804), either direction.
    MercatorVariantA(MercatorAParams),
    /// Popular Visualisation Pseudo Mercator (EPSG:1024), either
    /// direction.
    PopularVisualisationPseudoMercator(WebMercatorParams),
    /// Transverse Mercator (EPSG:9807), either direction, computed with
    /// the JHS formulas.
    TransverseMercator(TransverseMercatorParams),
    /// Lambert Conic Conformal (2SP), EPSG:9802, either direction.
    LambertConicConformal2Sp(LambertConicParams),
    /// Lambert Conic Conformal (1SP), EPSG:9801, either direction.
    LambertConicConformal1Sp(LambertConicParams),
}

/// The GEODESIA-authority identity of the general per-axis unit
/// conversion. No authority registers a horizontal or general change of
/// unit (see the module documentation), so the engine defines this one
/// and never attributes it to EPSG.
fn geodesia_unit_conversion_id() -> Result<ObjectId, PipelineConstructionError> {
    let authority = Authority::custom("GEODESIA").map_err(|_| internal_identity_error())?;
    let code = Code::text("unit-conversion").map_err(|_| internal_identity_error())?;
    Ok(ObjectId::new(authority, code))
}

// "GEODESIA" and "unit-conversion" satisfy every rule the identity
// constructors check; this error is unreachable and kept loud rather than
// papered over with a panic path.
fn internal_identity_error() -> PipelineConstructionError {
    PipelineConstructionError::InvalidParameter {
        field: "engine-defined method identity",
        reason: "identity construction failed",
    }
}

impl Method {
    /// The method's identity and published (or engine-defined) name,
    /// derived from the configuration.
    fn identity(
        &self,
        input_axes: &[Axis],
    ) -> Result<(ObjectId, &'static str), PipelineConstructionError> {
        match self {
            // Registry identities verified (module header).
            Method::AxisOrderChange(AxisOrderConfig::Swap2D) => {
                Ok((ObjectId::epsg(9843), "Axis Order Reversal (2D)"))
            }
            Method::AxisOrderChange(AxisOrderConfig::GeographicSwap3D) => Ok((
                ObjectId::epsg(9844),
                "Axis Order Reversal (Geographic3D horizontal)",
            )),
            Method::AxisOrderChange(AxisOrderConfig::HeightDepthFlip) => {
                Ok((ObjectId::epsg(1068), "Height Depth Reversal"))
            }
            Method::UnitConversion(params) => {
                if params.is_registered_vertical(input_axes) {
                    Ok((ObjectId::epsg(1104), "Change of Vertical Unit"))
                } else {
                    Ok((geodesia_unit_conversion_id()?, "Unit conversion (per axis)"))
                }
            }
            // EPSG:9602 covers both directions under one identity.
            // Verified against the registry rendering
            // "Geographic/geocentric conversions", parameter-less, source
            // EPSG Guidance Note 7-2.
            Method::GeographicGeocentric(_) => {
                Ok((ObjectId::epsg(9602), "Geographic/geocentric conversions"))
            }
            // The three Helmert identities, verified against the registry
            // renderings "Geocentric translations (geocentric domain)"
            // (1031), "Position Vector transformation (geocentric domain)"
            // (1033), and "Coordinate Frame rotation (geocentric domain)"
            // (1032). The convention is the identity (P2). The same
            // rotation positive under one convention is negative under the
            // other, so a convention can never be a parameter.
            Method::GeocentricTranslations(_) => Ok((
                ObjectId::epsg(1031),
                "Geocentric translations (geocentric domain)",
            )),
            Method::PositionVectorTransformation(_) => Ok((
                ObjectId::epsg(1033),
                "Position Vector transformation (geocentric domain)",
            )),
            Method::CoordinateFrameRotation(_) => Ok((
                ObjectId::epsg(1032),
                "Coordinate Frame rotation (geocentric domain)",
            )),
            // The projection identities, verified against the registry
            // renderings "Mercator (variant A)" (9804, reversible,
            // latitude of natural origin mandatory zero and unused in
            // the formulas) and "Popular Visualisation Pseudo Mercator"
            // (1024, reversible, spherical formulas with R = a). Each
            // covers both directions under one identity.
            Method::MercatorVariantA(_) => Ok((ObjectId::epsg(9804), "Mercator (variant A)")),
            Method::PopularVisualisationPseudoMercator(_) => Ok((
                ObjectId::epsg(1024),
                "Popular Visualisation Pseudo Mercator",
            )),
            // Verified against the registry rendering of method 9807
            // "Transverse Mercator", reversible, parameters 8801, 8802,
            // 8805, 8806, 8807, information source EPSG Guidance Note
            // 7-2. Both directions fall under the one identity.
            Method::TransverseMercator(_) => Ok((ObjectId::epsg(9807), "Transverse Mercator")),
            // Verified against the registry renderings of method 9802
            // "Lambert Conic Conformal (2SP)", reversible, parameters
            // 8821, 8822, 8823, 8824, 8826, 8827, and method 9801
            // "Lambert Conic Conformal (1SP)", reversible, parameters
            // 8801, 8802, 8805, 8806, 8807; information source EPSG
            // Guidance Note 7-2. Each covers both directions under its
            // one identity; the layout is the method, so the variant
            // carries it.
            Method::LambertConicConformal2Sp(_) => {
                Ok((ObjectId::epsg(9802), "Lambert Conic Conformal (2SP)"))
            }
            Method::LambertConicConformal1Sp(_) => {
                Ok((ObjectId::epsg(9801), "Lambert Conic Conformal (1SP)"))
            }
        }
    }
}

// ===========================================================================
// Step
// ===========================================================================

/// One pipeline step, a method with its interfaces, identity, accuracy,
/// and optional area-of-use extent.
#[derive(Clone, Debug)]
pub struct Step {
    method: Method,
    method_id: ObjectId,
    method_name: &'static str,
    accuracy: StepAccuracy,
    parameter_source: AccuracySource,
    /// The declared frame pair of a transformation step, in order; None
    /// for conversions, which change representation, never datum.
    frame_pair: Option<(ObjectId, ObjectId)>,
    extent: Option<Extent>,
    pub(crate) extent_check: Option<crate::pipeline::ExtentCheck>,
    input_axes: Vec<Axis>,
    output_axes: Vec<Axis>,
    /// The registry status of the record this step came from; every path
    /// that is not the loader's builds current steps.
    status: crate::catalog::entry::Status,
    /// Whether the authority marks the step's method reversible; every
    /// method the engine implements is, so every path that is not the
    /// loader's sets true.
    reversible: bool,
    /// The identity of the operation record this step came from, for the
    /// deprecation line and the reversibility refusal; None outside the
    /// loader.
    operation: Option<ObjectId>,
    /// The record's name, for the deprecation line; None outside the
    /// loader, which renders the identity alone.
    record_name: Option<&'static str>,
    /// The identity of the catalog the step came from; None outside the
    /// loader, so core-only explanations keep their existing catalog
    /// version line.
    pub(crate) catalog: Option<&'static crate::catalog::CatalogIdentity>,
}

impl Step {
    /// Builds a step from a typed method and the axes of the interface it
    /// consumes; the output interface is derived from the method. The
    /// parameter source is recorded as caller-supplied.
    ///
    /// An extent may be attached only when the input interface resolves a
    /// geographic longitude and latitude (exactly one east-or-west and one
    /// north-or-south angular axis), because the per-point area check is
    /// evaluated against this step's input and must be total, never
    /// silently skipped.
    ///
    /// # Errors
    ///
    /// [`PipelineConstructionError::InvalidParameter`] when the method
    /// does not fit the input axes (arity, unit kinds, axis directions,
    /// per-axis units) or an extent is attached to a non-geographic
    /// interface.
    pub fn new(
        method: Method,
        input_axes: Vec<Axis>,
        extent: Option<Extent>,
    ) -> Result<Self, PipelineConstructionError> {
        if is_transformation(&method) {
            // A transformation without a stated accuracy is an
            // uncharacterizable result waiting to happen; the dedicated
            // constructor carries the accuracy and the frame pair.
            return Err(PipelineConstructionError::AccuracyUnstatable {
                method: transformation_name(&method),
            });
        }
        let accuracy = StepAccuracy::exact_for_method(&method);
        Self::build(
            method,
            AccuracySource::CallerSupplied,
            accuracy,
            None,
            input_axes,
            extent,
        )
    }

    /// Builds a transformation step, a method that changes the reference
    /// frame, carrying its declared frame pair, in order, and the caller's
    /// stated accuracy claim.
    ///
    /// The interface is fixed by the geocentric domain (X, Y, Z in
    /// meters); the frame pair is validated against the pipeline's frame
    /// flow at build time, and `inverse()` swaps it.
    ///
    /// # Errors
    ///
    /// - [`PipelineConstructionError::InvalidParameter`] when the method
    ///   is not a transformation, a parameter is not finite, the frame
    ///   pair is identical, or the stated accuracy is not a positive
    ///   finite figure.
    pub fn transformation(
        method: Method,
        source_frame: ObjectId,
        target_frame: ObjectId,
        stated_accuracy_m: f64,
        extent: Option<Extent>,
    ) -> Result<Self, PipelineConstructionError> {
        Self::transformation_with_source(
            method,
            source_frame,
            target_frame,
            stated_accuracy_m,
            AccuracySource::CallerSupplied,
            extent,
        )
    }

    /// The shared transformation constructor. The catalog passes its own
    /// sourced identity, and the public path passes the caller's claim.
    pub(crate) fn transformation_with_source(
        method: Method,
        source_frame: ObjectId,
        target_frame: ObjectId,
        stated_accuracy_m: f64,
        accuracy_source: AccuracySource,
        extent: Option<Extent>,
    ) -> Result<Self, PipelineConstructionError> {
        let name = if is_transformation(&method) {
            transformation_name(&method)
        } else {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "transformation step",
                reason: "the method is a conversion; use Step::new",
            });
        };
        validate_transformation_parameters(&method, name)?;
        if source_frame == target_frame {
            return Err(PipelineConstructionError::InvalidParameter {
                field: name,
                reason: "source and target frames are identical; a transformation changes frames",
            });
        }
        let accuracy =
            StepAccuracy::stated_for_method(stated_accuracy_m, accuracy_source.clone(), &method)
                .map_err(|_| PipelineConstructionError::InvalidParameter {
                    field: name,
                    reason: "the stated accuracy must be a positive finite figure in meters",
                })?;
        Self::build(
            method,
            accuracy_source,
            accuracy,
            Some((source_frame, target_frame)),
            geocentric_meter_axes(),
            extent,
        )
    }

    /// Builds a step from a [`ConversionRecord`], the named, fallible
    /// boundary between catalog data and typed steps. `parameter_source`
    /// records where the record came from (a core-catalog CRS's defining
    /// conversion, or the caller). The output interface must be supplied,
    /// because parameter-less registry methods state their effect through
    /// the interfaces; it is validated against the method, never trusted.
    ///
    /// Recognized records: EPSG:9843, EPSG:9844, EPSG:1068 (parameter-less
    /// axis operations), EPSG:1104 (parameter-less vertical unit change),
    /// deprecated EPSG:1069, whose "Unit conversion scalar" is
    /// cross-checked against the vetted unit factors rather than used as a
    /// factor, and the projection records EPSG:1024 (Popular Visualisation
    /// Pseudo Mercator), EPSG:9804 (Mercator variant A), EPSG:9807
    /// (Transverse Mercator), EPSG:9802 (Lambert Conic Conformal (2SP)),
    /// and EPSG:9801 (Lambert Conic Conformal (1SP)), which require
    /// the base CRS's ellipsoid, every defining parameter present by its
    /// registry name, angular parameters in degrees, linear parameters in
    /// meters, and the scale factor in unity. Every other method is
    /// [`MethodNotImplemented`], the boundary where a catalog knows more
    /// than the engine computes.
    ///
    /// [`MethodNotImplemented`]: PipelineConstructionError::MethodNotImplemented
    ///
    /// # Errors
    ///
    /// - [`PipelineConstructionError::MethodNotImplemented`] for a method
    ///   outside the set above.
    /// - [`PipelineConstructionError::MissingParameter`] for an EPSG:1069
    ///   record without its scalar.
    /// - [`PipelineConstructionError::InvalidParameter`] for a record
    ///   whose interfaces or parameters do not describe its method.
    pub fn from_record(
        record: &ConversionRecord,
        parameter_source: AccuracySource,
        base_ellipsoid: Option<&Ellipsoid>,
        input_axes: Vec<Axis>,
        output_axes: &[Axis],
        extent: Option<Extent>,
    ) -> Result<Self, PipelineConstructionError> {
        let method = Self::method_from_record(record, base_ellipsoid, &input_axes, output_axes)?;
        let accuracy = StepAccuracy::exact_for_method(&method);
        let step = Self::build(method, parameter_source, accuracy, None, input_axes, extent)?;
        if !axes_equal(&step.output_axes, output_axes) {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "record output interface",
                reason: "the stated output interface does not describe the record's method",
            });
        }
        Ok(step)
    }

    /// The record methods the engine builds without an ellipsoid, which
    /// are the axis operations and the unit changes.
    fn is_structural_record(id: &ObjectId) -> bool {
        [9843, 9844, 1068, 1104, 1069]
            .iter()
            .any(|code| *id == ObjectId::epsg(*code))
    }

    /// The projection records: EPSG:1024, EPSG:9804, and EPSG:9807, each
    /// built from its base CRS's ellipsoid and the record's defining
    /// parameters. `None` for any other method.
    fn projection_from_record(
        record: &ConversionRecord,
        base_ellipsoid: Option<&Ellipsoid>,
        input_axes: &[Axis],
    ) -> Option<Result<Method, PipelineConstructionError>> {
        let id = record.method();
        let field = if *id == ObjectId::epsg(1024) {
            "Popular Visualisation Pseudo Mercator"
        } else if *id == ObjectId::epsg(9804) {
            "Mercator (variant A)"
        } else if *id == ObjectId::epsg(9807) {
            "Transverse Mercator"
        } else if *id == ObjectId::epsg(9802) {
            "Lambert Conic Conformal (2SP)"
        } else if *id == ObjectId::epsg(9801) {
            "Lambert Conic Conformal (1SP)"
        } else {
            return None;
        };
        let Some(ellipsoid) = base_ellipsoid else {
            return Some(Err(PipelineConstructionError::InvalidParameter {
                field,
                reason: "a projection record needs its base CRS's ellipsoid",
            }));
        };
        let direction = projection_direction_from_axes(input_axes);
        Some(Self::projection_params(record, id, ellipsoid, direction))
    }

    fn projection_params(
        record: &ConversionRecord,
        id: &ObjectId,
        ellipsoid: &Ellipsoid,
        direction: ProjectionDirection,
    ) -> Result<Method, PipelineConstructionError> {
        // The 2SP layout names its parameters from the false origin
        // (GN 7-2 Table 4), so it reads them before the natural-origin
        // reads the other projections share.
        if *id == ObjectId::epsg(9802) {
            let params = LambertConicParams::two_standard_parallels(
                direction,
                ellipsoid,
                record_angular_degrees(record, "Latitude of false origin")?,
                record_angular_degrees(record, "Longitude of false origin")?,
                record_angular_degrees(record, "Latitude of 1st standard parallel")?,
                record_angular_degrees(record, "Latitude of 2nd standard parallel")?,
                record_linear_meters(record, "Easting at false origin")?,
                record_linear_meters(record, "Northing at false origin")?,
            )?;
            return Ok(Method::LambertConicConformal2Sp(params));
        }
        let latitude = record_angular_degrees(record, "Latitude of natural origin")?;
        let longitude = record_angular_degrees(record, "Longitude of natural origin")?;
        if *id == ObjectId::epsg(1024) {
            let params = WebMercatorParams::new(
                direction,
                ellipsoid,
                latitude,
                longitude,
                record_linear_meters(record, "False easting")?,
                record_linear_meters(record, "False northing")?,
            )?;
            return Ok(Method::PopularVisualisationPseudoMercator(params));
        }
        let scale = record_unity_scale(record, "Scale factor at natural origin")?;
        let false_easting = record_linear_meters(record, "False easting")?;
        let false_northing = record_linear_meters(record, "False northing")?;
        if *id == ObjectId::epsg(9801) {
            let params = LambertConicParams::one_standard_parallel(
                direction,
                ellipsoid,
                latitude,
                longitude,
                scale,
                false_easting,
                false_northing,
            )?;
            Ok(Method::LambertConicConformal1Sp(params))
        } else if *id == ObjectId::epsg(9804) {
            let params = MercatorAParams::new(
                direction,
                ellipsoid,
                latitude,
                longitude,
                scale,
                false_easting,
                false_northing,
            )?;
            Ok(Method::MercatorVariantA(params))
        } else {
            let params = TransverseMercatorParams::new(
                direction,
                ellipsoid,
                latitude,
                longitude,
                scale,
                false_easting,
                false_northing,
            )?;
            Ok(Method::TransverseMercator(params))
        }
    }

    fn method_from_record(
        record: &ConversionRecord,
        base_ellipsoid: Option<&Ellipsoid>,
        input_axes: &[Axis],
        output_axes: &[Axis],
    ) -> Result<Method, PipelineConstructionError> {
        let id = record.method();
        if let Some(method) = Self::projection_from_record(record, base_ellipsoid, input_axes) {
            return method;
        }
        // A structural record takes no ellipsoid, and an ellipsoid passed
        // with one is a caller error, refused rather than ignored,
        // because an argument accepted quietly hides the mistake it came
        // with. An unrecognized method still refuses on its identity
        // below, since the identity refusal is the deeper fact about such
        // a record.
        if base_ellipsoid.is_some() && Self::is_structural_record(id) {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "base ellipsoid",
                reason: "this record's method takes no ellipsoid; the argument applies to \
                         projection records only",
            });
        }
        if *id == ObjectId::epsg(9843) {
            Ok(Method::AxisOrderChange(AxisOrderConfig::Swap2D))
        } else if *id == ObjectId::epsg(9844) {
            Ok(Method::AxisOrderChange(AxisOrderConfig::GeographicSwap3D))
        } else if *id == ObjectId::epsg(1068) {
            Ok(Method::AxisOrderChange(AxisOrderConfig::HeightDepthFlip))
        } else if *id == ObjectId::epsg(1104) {
            let method = Method::UnitConversion(unit_pairs_from_axes(input_axes, output_axes)?);
            // EPSG:1104 is registered for the vertical axis; a 1104 record
            // claiming anything else is malformed, not reinterpreted.
            let Method::UnitConversion(ref params) = method else {
                return Err(internal_identity_error());
            };
            if !params.is_registered_vertical(input_axes) {
                return Err(PipelineConstructionError::InvalidParameter {
                    field: "EPSG:1104 record",
                    reason: "Change of Vertical Unit applies to the vertical axis only",
                });
            }
            Ok(method)
        } else if *id == ObjectId::epsg(1069) {
            // Deprecated "Change of Vertical Unit" with parameter "Unit
            // conversion scalar" (EPSG:1051). The scalar is cross-checked
            // against the vetted unit factors; it is never used as the
            // factor (factors come from units, not record literals).
            let params = unit_pairs_from_axes(input_axes, output_axes)?;
            let scalar = record
                .parameters()
                .iter()
                .find(|p| p.name() == "Unit conversion scalar")
                .ok_or(PipelineConstructionError::MissingParameter {
                    parameter: "Unit conversion scalar",
                })?
                .value();
            for (from, to) in params.pairs() {
                if from == to {
                    continue;
                }
                let vetted = from.base_factor() / to.base_factor();
                // The registry prints the scalar to about 15 significant
                // digits; 1e-12 relative covers that printing exactly and
                // refuses anything that is not this conversion. The
                // comparison is written affirmatively so that a NaN scalar
                // fails it (NaN compares false), landing in the refusal.
                let agrees = crate::math::exact::fabs(scalar - vetted)
                    <= 1e-12 * crate::math::exact::fabs(vetted);
                if !agrees {
                    return Err(PipelineConstructionError::InvalidParameter {
                        field: "Unit conversion scalar",
                        reason: "the record's scalar disagrees with the vetted unit factors",
                    });
                }
            }
            Ok(Method::UnitConversion(params))
        } else {
            Err(PipelineConstructionError::MethodNotImplemented { method: id.clone() })
        }
    }

    /// The fallible half of construction: every derivation that can
    /// refuse (the output interface, the identity, the extent
    /// resolution), then the infallible assembly.
    fn build(
        method: Method,
        parameter_source: AccuracySource,
        accuracy: StepAccuracy,
        frame_pair: Option<(ObjectId, ObjectId)>,
        input_axes: Vec<Axis>,
        extent: Option<Extent>,
    ) -> Result<Self, PipelineConstructionError> {
        let output_axes = derive_output_axes(&method, &input_axes)?;
        let (method_id, method_name) = method.identity(&input_axes)?;
        let extent_check = match &extent {
            None => None,
            Some(_) => Some(crate::pipeline::ExtentCheck::resolve(&input_axes)?),
        };
        Ok(Self::assemble(StepParts {
            method,
            method_id,
            method_name,
            accuracy,
            parameter_source,
            frame_pair,
            extent,
            extent_check,
            input_axes,
            output_axes,
        }))
    }

    /// The infallible half of construction: the parts a successful
    /// `check_parts` run (the derivations in [`Step::build`]) produced,
    /// assembled with the non-loader context (current, reversible, no
    /// record identity, no catalog).
    fn assemble(parts: StepParts) -> Self {
        Self {
            method: parts.method,
            method_id: parts.method_id,
            method_name: parts.method_name,
            accuracy: parts.accuracy,
            parameter_source: parts.parameter_source,
            frame_pair: parts.frame_pair,
            extent: parts.extent,
            extent_check: parts.extent_check,
            input_axes: parts.input_axes,
            output_axes: parts.output_axes,
            status: crate::catalog::entry::Status::Current,
            reversible: true,
            operation: None,
            record_name: None,
            catalog: None,
        }
    }

    /// Attaches the loader's record context: the record's status, its
    /// identity and name, the authority's reversibility flag, and the
    /// catalog it came from.
    pub(crate) fn with_record_context(
        mut self,
        status: crate::catalog::entry::Status,
        operation: Option<ObjectId>,
        record_name: Option<&'static str>,
        reversible: bool,
        catalog: Option<&'static crate::catalog::CatalogIdentity>,
    ) -> Self {
        self.status = status;
        self.operation = operation;
        self.record_name = record_name;
        self.reversible = reversible;
        self.catalog = catalog;
        self
    }

    /// The registry status of the record this step came from; current for
    /// every step not built by a catalog lookup (D77).
    #[must_use]
    pub fn status(&self) -> crate::catalog::entry::Status {
        self.status
    }

    /// The identity named in the deprecation line and the reversibility
    /// refusal: the operation record's where the loader set one, the
    /// method's otherwise.
    pub(crate) fn component_id(&self) -> ObjectId {
        self.operation
            .clone()
            .unwrap_or_else(|| self.method_id.clone())
    }

    /// The record's name, where the loader set one.
    pub(crate) fn record_name(&self) -> Option<&'static str> {
        self.record_name
    }

    /// The method, with its parameters.
    #[must_use]
    pub fn method(&self) -> &Method {
        &self.method
    }

    /// The method identity this step reports (registry or engine-defined;
    /// module documentation).
    #[must_use]
    pub fn method_id(&self) -> &ObjectId {
        &self.method_id
    }

    /// The method's published (or engine-defined) name.
    #[must_use]
    pub fn method_name(&self) -> &'static str {
        self.method_name
    }

    /// The step's accuracy statement.
    #[must_use]
    pub fn accuracy(&self) -> &StepAccuracy {
        &self.accuracy
    }

    /// Where the step's parameters came from.
    #[must_use]
    pub fn parameter_source(&self) -> &AccuracySource {
        &self.parameter_source
    }

    /// The step's area-of-use extent, when one is attached.
    #[must_use]
    pub fn extent(&self) -> Option<&Extent> {
        self.extent.as_ref()
    }

    /// The axes of the interface this step consumes.
    #[must_use]
    pub fn input_axes(&self) -> &[Axis] {
        &self.input_axes
    }

    /// The axes of the interface this step produces.
    #[must_use]
    pub fn output_axes(&self) -> &[Axis] {
        &self.output_axes
    }

    /// This step's exact inverse. Every structural method is definitionally
    /// invertible, since the axis operations are self-inverse and a unit
    /// conversion inverts by swapping each pair. A step whose record the
    /// authority marks not reversible refuses before any arithmetic (D86).
    pub(crate) fn inverted(&self) -> Result<Step, PipelineConstructionError> {
        if !self.reversible {
            return Err(PipelineConstructionError::NotReversible {
                operation: self.component_id(),
            });
        }
        let method = crate::methods::inverted(&self.method)?;
        // The accuracy statement is direction-free (the registry states
        // one figure for a reversible transformation), and the frame pair
        // swaps with the direction. The record context travels: the
        // inverse of a deprecated step is still built on the deprecated
        // record.
        let inverted = Self::build(
            method,
            self.parameter_source.clone(),
            self.accuracy.clone(),
            self.frame_pair.clone().map(|(from, to)| (to, from)),
            self.output_axes.clone(),
            self.extent.clone(),
        )?;
        Ok(inverted.with_record_context(
            self.status,
            self.operation.clone(),
            self.record_name,
            self.reversible,
            self.catalog,
        ))
    }

    /// The declared frame pair of a transformation step, in order; None
    /// for conversions.
    #[must_use]
    pub fn frame_pair(&self) -> Option<&(ObjectId, ObjectId)> {
        self.frame_pair.as_ref()
    }

    /// Builds the step of a compile-time validated Helmert catalog entry.
    /// Infallible by construction: the token exists only where
    /// [`validate_helmert_entry`] passed inside a `const` evaluation, and
    /// it carries exactly the facts `check_parts` (the derivations in
    /// [`Step::build`]) would have produced for a Helmert method on
    /// geocentric meter axes, so nothing here can fail (D81).
    pub(crate) fn from_validated_helmert(token: ValidatedHelmert) -> Step {
        let params = HelmertSevenParams::new(
            token.translations_m,
            token.rotations_arcsec,
            token.scale_ppm,
        );
        // The Helmert identities of `Method::identity`, fixed facts of
        // the two variants (the registry renderings beside that match).
        let (method, method_id, method_name) = match token.kind {
            HelmertKind::PositionVector => (
                Method::PositionVectorTransformation(params),
                ObjectId::epsg(1033),
                "Position Vector transformation (geocentric domain)",
            ),
            HelmertKind::CoordinateFrame => (
                Method::CoordinateFrameRotation(params),
                ObjectId::epsg(1032),
                "Coordinate Frame rotation (geocentric domain)",
            ),
        };
        // The validator proved every identity's authority is EPSG, so the
        // conversions below are plain code lookups.
        let source = AccuracySource::CoreCatalog(ObjectId::epsg(token.source.code));
        let accuracy = StepAccuracy::stated_validated(token.accuracy_m, source.clone(), &method);
        Self::assemble(StepParts {
            method,
            method_id,
            method_name,
            accuracy,
            parameter_source: source,
            frame_pair: Some((
                ObjectId::epsg(token.source_frame.code),
                ObjectId::epsg(token.target_frame.code),
            )),
            extent: None,
            extent_check: None,
            input_axes: geocentric_meter_axes(),
            output_axes: geocentric_meter_axes(),
        })
    }
}

/// The parts a successful `check_parts` run produced, consumed by the
/// infallible `assemble`.
struct StepParts {
    method: Method,
    method_id: ObjectId,
    method_name: &'static str,
    accuracy: StepAccuracy,
    parameter_source: AccuracySource,
    frame_pair: Option<(ObjectId, ObjectId)>,
    extent: Option<Extent>,
    extent_check: Option<crate::pipeline::ExtentCheck>,
    input_axes: Vec<Axis>,
    output_axes: Vec<Axis>,
}

// ===========================================================================
// The compile-time validated Helmert token
// ===========================================================================

/// Which 7-parameter Helmert convention a validated entry names.
#[derive(Clone, Copy)]
pub(crate) enum HelmertKind {
    /// Position Vector transformation (EPSG:1033).
    PositionVector,
    /// Coordinate Frame rotation (EPSG:1032). No core entry uses it yet;
    /// the token covers both conventions so the next Helmert entry needs
    /// no new machinery.
    #[allow(dead_code)]
    CoordinateFrame,
}

/// A compile-time validated Helmert catalog entry. Produced only by
/// [`validate_helmert_entry`] inside the catalog's `catalog_entry!`
/// confinement, so a value of this type is proof the entry's checks
/// passed in a `const` evaluation; it is not a validation bypass, because
/// it exists only where the validators ran (D81).
#[derive(Clone, Copy)]
pub(crate) struct ValidatedHelmert {
    kind: HelmertKind,
    translations_m: [f64; 3],
    rotations_arcsec: [f64; 3],
    scale_ppm: f64,
    source_frame: crate::catalog::record::RecordId,
    target_frame: crate::catalog::record::RecordId,
    accuracy_m: f64,
    /// The parameter source identity (EPSG:1238 for the one core entry).
    source: crate::catalog::record::RecordId,
}

/// Every check `Step::transformation_with_source` makes for a Helmert
/// entry, in `const`: parameters finite; frames distinct; the accuracy
/// positive and finite; the method a transformation by construction (the
/// kind enum); and no extent (the token carries none). Each identity's
/// authority must be EPSG, so the token's identities convert without
/// fallibility. Panics on failure, which inside `catalog_entry!` is a
/// compile error and can never run in a program. The argument count is
/// the entry's field inventory, which is the point of a validator that
/// covers every field:
#[allow(clippy::too_many_arguments)]
pub(crate) const fn validate_helmert_entry(
    kind: HelmertKind,
    translations_m: [f64; 3],
    rotations_arcsec: [f64; 3],
    scale_ppm: f64,
    source_frame: crate::catalog::record::RecordId,
    target_frame: crate::catalog::record::RecordId,
    accuracy_m: f64,
    source: crate::catalog::record::RecordId,
) -> ValidatedHelmert {
    assert!(
        translations_m[0].is_finite()
            && translations_m[1].is_finite()
            && translations_m[2].is_finite()
            && rotations_arcsec[0].is_finite()
            && rotations_arcsec[1].is_finite()
            && rotations_arcsec[2].is_finite()
            && scale_ppm.is_finite(),
        "invalid core catalog entry: every Helmert parameter must be finite"
    );
    assert!(
        accuracy_m.is_finite() && accuracy_m > 0.0,
        "invalid core catalog entry: the stated accuracy must be a positive finite figure"
    );
    assert!(
        record_authority_is_epsg(&source_frame)
            && record_authority_is_epsg(&target_frame)
            && record_authority_is_epsg(&source),
        "invalid core catalog entry: the token's identities must be EPSG identities"
    );
    assert!(
        source_frame.code != target_frame.code,
        "invalid core catalog entry: source and target frames are identical"
    );
    ValidatedHelmert {
        kind,
        translations_m,
        rotations_arcsec,
        scale_ppm,
        source_frame,
        target_frame,
        accuracy_m,
        source,
    }
}

/// Whether a record identity's authority is exactly `EPSG`.
const fn record_authority_is_epsg(id: &crate::catalog::record::RecordId) -> bool {
    let bytes = id.authority.as_bytes();
    bytes.len() == 4 && bytes[0] == b'E' && bytes[1] == b'P' && bytes[2] == b'S' && bytes[3] == b'G'
}

/// Derives a unit-conversion parameter set from an input/output interface
/// pair with the same directions and per-axis `(from, to)` units.
fn unit_pairs_from_axes(
    input_axes: &[Axis],
    output_axes: &[Axis],
) -> Result<UnitConversionParams, PipelineConstructionError> {
    if input_axes.len() != output_axes.len() {
        return Err(PipelineConstructionError::InvalidParameter {
            field: "unit conversion interfaces",
            reason: "input and output interfaces must have the same arity",
        });
    }
    if input_axes
        .iter()
        .zip(output_axes)
        .any(|(a, b)| a.direction() != b.direction())
    {
        return Err(PipelineConstructionError::InvalidParameter {
            field: "unit conversion interfaces",
            reason: "a unit conversion keeps every axis direction",
        });
    }
    UnitConversionParams::new(
        input_axes
            .iter()
            .zip(output_axes)
            .map(|(a, b)| (a.unit().clone(), b.unit().clone()))
            .collect(),
    )
}

// ===========================================================================
// Geographic/geocentric interface checks
// ===========================================================================

/// Whether a method changes the reference frame.
fn is_transformation(method: &Method) -> bool {
    matches!(
        method,
        Method::GeocentricTranslations(_)
            | Method::PositionVectorTransformation(_)
            | Method::CoordinateFrameRotation(_)
    )
}

/// The transformation's registry name, for error fields. Non-transformation
/// methods never reach this; the empty name marks that impossibility
/// without inventing one.
fn transformation_name(method: &Method) -> &'static str {
    match method {
        Method::GeocentricTranslations(_) => "Geocentric translations (geocentric domain)",
        Method::PositionVectorTransformation(_) => {
            "Position Vector transformation (geocentric domain)"
        }
        Method::CoordinateFrameRotation(_) => "Coordinate Frame rotation (geocentric domain)",
        _ => "",
    }
}

/// Parameter validation at the step boundary. Every figure must be
/// finite.
fn validate_transformation_parameters(
    method: &Method,
    name: &'static str,
) -> Result<(), PipelineConstructionError> {
    let finite = match method {
        Method::GeocentricTranslations(params) => {
            params.translations_m().iter().all(|v| v.is_finite())
        }
        Method::PositionVectorTransformation(params) | Method::CoordinateFrameRotation(params) => {
            params.all_finite()
        }
        _ => true,
    };
    if finite {
        Ok(())
    } else {
        Err(PipelineConstructionError::InvalidParameter {
            field: name,
            reason: "every transformation parameter must be finite",
        })
    }
}

fn geographic_geocentric_interface_error(reason: &'static str) -> PipelineConstructionError {
    PipelineConstructionError::InvalidParameter {
        field: "Geographic/geocentric conversions",
        reason,
    }
}

/// The geographic side of the conversion, exactly longitude east in
/// degrees, latitude north in degrees, and ellipsoidal height up in
/// meters.
fn require_lon_lat_height_degrees_meters(axes: &[Axis]) -> Result<(), PipelineConstructionError> {
    let [lon, lat, height] = axes else {
        return Err(geographic_geocentric_interface_error(
            "the geographic interface must have exactly 3 axes",
        ));
    };
    let degree = ObjectId::epsg(9102);
    let meter = ObjectId::epsg(9001);
    if lon.direction() != AxisDirection::East
        || lat.direction() != AxisDirection::North
        || height.direction() != AxisDirection::Up
    {
        return Err(geographic_geocentric_interface_error(
            "the geographic interface must be east, north, up; compose axis-order steps first",
        ));
    }
    if *lon.unit().id() != degree || *lat.unit().id() != degree || *height.unit().id() != meter {
        return Err(geographic_geocentric_interface_error(
            "the geographic interface must carry degrees and meters; compose unit steps first",
        ));
    }
    Ok(())
}

/// The geocentric side of the conversion, X, Y, Z in meters.
fn require_geocentric_meters(axes: &[Axis]) -> Result<(), PipelineConstructionError> {
    let [x, y, z] = axes else {
        return Err(geographic_geocentric_interface_error(
            "the geocentric interface must have exactly 3 axes",
        ));
    };
    let meter = ObjectId::epsg(9001);
    if x.direction() != AxisDirection::GeocentricX
        || y.direction() != AxisDirection::GeocentricY
        || z.direction() != AxisDirection::GeocentricZ
    {
        return Err(geographic_geocentric_interface_error(
            "the geocentric interface must be geocentric X, Y, Z",
        ));
    }
    if *x.unit().id() != meter || *y.unit().id() != meter || *z.unit().id() != meter {
        return Err(geographic_geocentric_interface_error(
            "the geocentric interface must carry meters",
        ));
    }
    Ok(())
}

/// Reads a named angular record parameter, requiring degrees. The
/// registry states these parameters in degrees in the closed catalog,
/// and a record in another unit is refused, never converted silently.
fn record_angular_degrees(
    record: &ConversionRecord,
    name: &'static str,
) -> Result<f64, PipelineConstructionError> {
    record_parameter(record, name, &ObjectId::epsg(9102), "degrees")
}

/// Reads a named linear record parameter, requiring meters.
fn record_linear_meters(
    record: &ConversionRecord,
    name: &'static str,
) -> Result<f64, PipelineConstructionError> {
    record_parameter(record, name, &ObjectId::epsg(9001), "meters")
}

/// Reads a named scale record parameter, requiring unity.
fn record_unity_scale(
    record: &ConversionRecord,
    name: &'static str,
) -> Result<f64, PipelineConstructionError> {
    record_parameter(record, name, &ObjectId::epsg(9201), "unity")
}

/// Direction from a projection record's input interface. Two angular
/// axes run the projection forward, and anything else runs it in
/// reverse; the interface itself is validated by the method's own
/// derivation afterward.
fn projection_direction_from_axes(input_axes: &[Axis]) -> ProjectionDirection {
    if input_axes.len() == 2
        && input_axes
            .iter()
            .all(|axis| axis.unit().kind() == UnitKind::Angular)
    {
        ProjectionDirection::GeographicToProjected
    } else {
        ProjectionDirection::ProjectedToGeographic
    }
}

fn record_parameter(
    record: &ConversionRecord,
    name: &'static str,
    unit_id: &ObjectId,
    unit_word: &'static str,
) -> Result<f64, PipelineConstructionError> {
    let parameter = record
        .parameters()
        .iter()
        .find(|parameter| parameter.name() == name)
        .ok_or(PipelineConstructionError::MissingParameter { parameter: name })?;
    if parameter.unit().id() != unit_id {
        return Err(PipelineConstructionError::InvalidParameter {
            field: name,
            reason: match unit_word {
                "degrees" => "this parameter must be stated in degrees",
                "unity" => "this parameter must be stated in unity",
                _ => "this parameter must be stated in meters",
            },
        });
    }
    Ok(parameter.value())
}

fn projection_interface_error(reason: &'static str) -> PipelineConstructionError {
    PipelineConstructionError::InvalidParameter {
        field: "Map projections",
        reason,
    }
}

fn require_lon_lat_degrees(axes: &[Axis]) -> Result<(), PipelineConstructionError> {
    let [lon, lat] = axes else {
        return Err(projection_interface_error(
            "the geographic interface must have exactly 2 axes",
        ));
    };
    let degree = ObjectId::epsg(9102);
    if lon.direction() != AxisDirection::East || lat.direction() != AxisDirection::North {
        return Err(projection_interface_error(
            "the geographic interface must be east then north; compose axis-order steps first",
        ));
    }
    if *lon.unit().id() != degree || *lat.unit().id() != degree {
        return Err(projection_interface_error(
            "the geographic interface must carry degrees; compose unit steps first",
        ));
    }
    Ok(())
}

fn require_easting_northing_meters(axes: &[Axis]) -> Result<(), PipelineConstructionError> {
    let [easting, northing] = axes else {
        return Err(projection_interface_error(
            "the projected interface must have exactly 2 axes",
        ));
    };
    let meter = ObjectId::epsg(9001);
    if easting.direction() != AxisDirection::East || northing.direction() != AxisDirection::North {
        return Err(projection_interface_error(
            "the projected interface must be east then north; compose axis-order steps first",
        ));
    }
    if *easting.unit().id() != meter || *northing.unit().id() != meter {
        return Err(projection_interface_error(
            "the projected interface must carry meters; compose unit steps first",
        ));
    }
    Ok(())
}

fn lon_lat_degree_axes() -> Vec<Axis> {
    let degree = crate::catalog::core::degree().clone();
    vec![
        Axis::new(AxisDirection::East, degree.clone()),
        Axis::new(AxisDirection::North, degree),
    ]
}

fn easting_northing_meter_axes() -> Vec<Axis> {
    let meter = crate::catalog::core::meter().clone();
    vec![
        Axis::new(AxisDirection::East, meter.clone()),
        Axis::new(AxisDirection::North, meter),
    ]
}

fn geocentric_meter_axes() -> Vec<Axis> {
    vec![
        Axis::new(
            AxisDirection::GeocentricX,
            crate::catalog::core::meter().clone(),
        ),
        Axis::new(
            AxisDirection::GeocentricY,
            crate::catalog::core::meter().clone(),
        ),
        Axis::new(
            AxisDirection::GeocentricZ,
            crate::catalog::core::meter().clone(),
        ),
    ]
}

fn lon_lat_height_degree_meter_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, crate::catalog::core::degree().clone()),
        Axis::new(AxisDirection::North, crate::catalog::core::degree().clone()),
        Axis::new(AxisDirection::Up, crate::catalog::core::meter().clone()),
    ]
}

/// The EPSG:1068 interface derivation. The vertical axis's positive
/// direction reverses, and source and target carry the same unit.
fn height_depth_flip_axes(input_axes: &[Axis]) -> Result<Vec<Axis>, PipelineConstructionError> {
    if input_axes.len() != 3 {
        return Err(PipelineConstructionError::InvalidParameter {
            field: "Height Depth Reversal",
            reason: "the input interface must have exactly 3 axes",
        });
    }
    let vertical = &input_axes[2];
    let flipped = match vertical.direction() {
        AxisDirection::Up => AxisDirection::Down,
        AxisDirection::Down => AxisDirection::Up,
        _ => {
            return Err(PipelineConstructionError::InvalidParameter {
                field: "Height Depth Reversal",
                reason: "the third axis must point up or down",
            });
        }
    };
    Ok(vec![
        input_axes[0].clone(),
        input_axes[1].clone(),
        Axis::new(flipped, vertical.unit().clone()),
    ])
}

/// Derives a step's output interface from its method and input interface,
/// validating the fit.
fn derive_output_axes(
    method: &Method,
    input_axes: &[Axis],
) -> Result<Vec<Axis>, PipelineConstructionError> {
    match method {
        Method::AxisOrderChange(AxisOrderConfig::Swap2D) => {
            // EPSG:9843 reverses the order of the axes of any 2D CRS.
            if input_axes.len() != 2 {
                return Err(PipelineConstructionError::InvalidParameter {
                    field: "Axis Order Reversal (2D)",
                    reason: "the input interface must have exactly 2 axes",
                });
            }
            Ok(vec![input_axes[1].clone(), input_axes[0].clone()])
        }
        Method::AxisOrderChange(AxisOrderConfig::GeographicSwap3D) => {
            // EPSG:9844 swaps the horizontal axes of a geographic 3D CRS.
            if input_axes.len() != 3
                || input_axes[0].unit().kind() != UnitKind::Angular
                || input_axes[1].unit().kind() != UnitKind::Angular
                || input_axes[2].unit().kind() != UnitKind::Linear
            {
                return Err(PipelineConstructionError::InvalidParameter {
                    field: "Axis Order Reversal (Geographic3D horizontal)",
                    reason: "the input interface must be geographic 3D (two angular axes, then a linear one)",
                });
            }
            Ok(vec![
                input_axes[1].clone(),
                input_axes[0].clone(),
                input_axes[2].clone(),
            ])
        }
        Method::AxisOrderChange(AxisOrderConfig::HeightDepthFlip) => {
            height_depth_flip_axes(input_axes)
        }
        Method::GeographicGeocentric(params) => match params.direction() {
            // The kernel's interface is fixed as longitude east and
            // latitude north in degrees and ellipsoidal height up in
            // meters, against geocentric X/Y/Z in meters. Other axis
            // orders, directions, and units compose through the
            // structural methods. A fixed interface keeps the kernel a
            // pure function whose unit handling cannot drift per call
            // site.
            GeocentricDirection::GeographicToGeocentric => {
                require_lon_lat_height_degrees_meters(input_axes)?;
                Ok(geocentric_meter_axes())
            }
            GeocentricDirection::GeocentricToGeographic => {
                require_geocentric_meters(input_axes)?;
                Ok(lon_lat_height_degree_meter_axes())
            }
        },
        // The Helmert methods live entirely in the geocentric domain, so
        // the interface is X, Y, Z in meters on both sides.
        Method::GeocentricTranslations(_)
        | Method::PositionVectorTransformation(_)
        | Method::CoordinateFrameRotation(_) => {
            require_geocentric_meters(input_axes)?;
            Ok(geocentric_meter_axes())
        }
        // The projection kernels' interfaces are fixed, as EPSG:9602's
        // is, as longitude east then latitude north in degrees against
        // easting east then northing north in meters. Other orders and
        // units compose through the structural methods.
        Method::MercatorVariantA(MercatorAParams { direction, .. })
        | Method::PopularVisualisationPseudoMercator(WebMercatorParams { direction, .. })
        | Method::TransverseMercator(TransverseMercatorParams { direction, .. })
        | Method::LambertConicConformal2Sp(LambertConicParams { direction, .. })
        | Method::LambertConicConformal1Sp(LambertConicParams { direction, .. }) => match direction
        {
            ProjectionDirection::GeographicToProjected => {
                require_lon_lat_degrees(input_axes)?;
                Ok(easting_northing_meter_axes())
            }
            ProjectionDirection::ProjectedToGeographic => {
                require_easting_northing_meters(input_axes)?;
                Ok(lon_lat_degree_axes())
            }
        },
        Method::UnitConversion(params) => {
            if params.pairs().len() != input_axes.len() {
                return Err(PipelineConstructionError::InvalidParameter {
                    field: "unit conversion pairs",
                    reason: "one pair per input axis is required",
                });
            }
            let mut output = Vec::with_capacity(input_axes.len());
            for (axis, (from, to)) in input_axes.iter().zip(params.pairs()) {
                if axis.unit() != from {
                    return Err(PipelineConstructionError::InvalidParameter {
                        field: "unit conversion pair",
                        reason: "a pair's source unit must equal the input axis unit",
                    });
                }
                output.push(Axis::new(axis.direction(), to.clone()));
            }
            Ok(output)
        }
    }
}

/// Interface equality, meaning the same arity and, per axis, the same
/// direction and the same unit value.
pub(crate) fn axes_equal(a: &[Axis], b: &[Axis]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| x.direction() == y.direction() && x.unit() == y.unit())
}
