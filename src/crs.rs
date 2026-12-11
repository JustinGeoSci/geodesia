// src/crs.rs

//! Coordinate reference systems.
//!
//! A [`Crs`] carries exactly the facts whose absence would allow a
//! silently wrong answer, namely the authority-qualified identity, the
//! kind and its datum, per-axis order, direction, and unit, and the
//! optional area-of-use extent. Peripheral vocabulary (names, aliases,
//! scopes, remarks) is deliberately absent.
//!
//! There is no `==` on [`Crs`]. "The same CRS?" has several correct
//! answers, and each is asked through a named comparison:
//! [`Crs::same_identity`] (authority + code equality) and
//! [`Crs::same_datum`] (ensemble-aware frame-identity comparison).
//! Definitional equivalence is a catalog-informed question, and no
//! comparison here answers it.

use alloc::borrow::Cow;
use alloc::vec::Vec;

use crate::authority::ObjectId;
use crate::axis::{CartesianCs, EllipsoidalCs};
use crate::datum::{DatumSameness, GeodeticDatum};
use crate::error::ConstructionError;
use crate::extent::Extent;
use crate::unit::Unit;

// ===========================================================================
// Conversion record
// ===========================================================================

/// One parameter of a projected CRS's defining conversion, with its
/// name, value, and unit. This is data, not behavior. Recording the
/// conversion is independent of computing it, and a conversion the
/// engine knows but does not compute stays expressible.
#[derive(Clone, Debug)]
pub struct ConversionParameter {
    name: Cow<'static, str>,
    value: f64,
    unit: Unit,
}

impl ConversionParameter {
    /// Builds a parameter from its published name, value, and unit.
    ///
    /// # Errors
    ///
    /// - [`ConstructionError::InvalidText`] when the name is empty.
    /// - [`ConstructionError::NonFiniteValue`] when the value is NaN or
    ///   infinite.
    pub fn new(name: &str, value: f64, unit: Unit) -> Result<Self, ConstructionError> {
        match validate_conversion_parameter(name, value) {
            Ok(()) => Ok(Self {
                name: Cow::Owned(name.into()),
                value,
                unit,
            }),
            Err(error) => Err(error),
        }
    }

    /// The compile-time twin of [`ConversionParameter::new`]: the same
    /// validator, panicking on a rule violation so that, inside a `const`
    /// evaluation, an invalid entry is a compile error. Reachable only
    /// through the catalog's `catalog_entry!` confinement.
    pub(crate) const fn new_static(name: &'static str, value: f64, unit: Unit) -> Self {
        match validate_conversion_parameter(name, value) {
            Ok(()) => Self {
                name: Cow::Borrowed(name),
                value,
                unit,
            },
            Err(_) => panic!("invalid core catalog entry: ConversionParameter"),
        }
    }

    /// The parameter's published name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The parameter's value, in [`Self::unit`].
    #[must_use]
    pub fn value(&self) -> f64 {
        self.value
    }

    /// The unit the value is expressed in.
    #[must_use]
    pub fn unit(&self) -> &Unit {
        &self.unit
    }
}

/// The defining conversion of a projected CRS: the operation method's
/// identity plus the parameter values. Data, not behavior.
#[derive(Clone, Debug)]
pub struct ConversionRecord {
    method: ObjectId,
    parameters: Cow<'static, [ConversionParameter]>,
}

impl ConversionRecord {
    /// Builds a conversion record from a method identity and parameters
    /// (each parameter already validated at its own construction).
    #[must_use]
    pub fn new(method: ObjectId, parameters: Vec<ConversionParameter>) -> Self {
        Self {
            method,
            parameters: Cow::Owned(parameters),
        }
    }

    /// The borrowed compile-time form of [`ConversionRecord::new`], for
    /// the catalog's `'static` parameter slices; infallible like `new`.
    pub(crate) const fn new_static(
        method: ObjectId,
        parameters: &'static [ConversionParameter],
    ) -> Self {
        Self {
            method,
            parameters: Cow::Borrowed(parameters),
        }
    }

    /// The operation method's identity (a map projection method, say).
    #[must_use]
    pub fn method(&self) -> &ObjectId {
        &self.method
    }

    /// The parameters, in published order.
    #[must_use]
    pub fn parameters(&self) -> &[ConversionParameter] {
        &self.parameters
    }
}

// ===========================================================================
// Geographic base of a projected CRS
// ===========================================================================

/// The geographic CRS a projected CRS is defined on, with its identity,
/// datum, and ellipsoidal coordinate system.
#[derive(Clone, Debug)]
pub struct GeographicBase {
    id: ObjectId,
    datum: GeodeticDatum,
    cs: EllipsoidalCs,
}

impl GeographicBase {
    /// Builds the base from its parts (each validated at its own
    /// construction).
    #[must_use]
    pub const fn new(id: ObjectId, datum: GeodeticDatum, cs: EllipsoidalCs) -> Self {
        Self { id, datum, cs }
    }

    /// The base geographic CRS's identity.
    #[must_use]
    pub const fn id(&self) -> &ObjectId {
        &self.id
    }

    /// The base's datum.
    #[must_use]
    pub fn datum(&self) -> &GeodeticDatum {
        &self.datum
    }

    /// The base's ellipsoidal coordinate system.
    #[must_use]
    pub fn cs(&self) -> &EllipsoidalCs {
        &self.cs
    }
}

// ===========================================================================
// CrsDefinition
// ===========================================================================

/// What kind of CRS this is, with the kind's defining parts.
///
/// Non-exhaustive: more kinds (vertical, compound, engineering) may be added
/// without breaking existing matches. Treat an unrecognized variant as a kind
/// you do not know how to operate on. Refuse, never coerce it to a kind you do
/// know.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub enum CrsDefinition {
    /// A geographic CRS (2D or 3D by its coordinate system's dimension).
    Geographic {
        /// The datum.
        datum: GeodeticDatum,
        /// The ellipsoidal coordinate system.
        cs: EllipsoidalCs,
    },
    /// A geocentric CRS.
    Geocentric {
        /// The datum.
        datum: GeodeticDatum,
        /// The Cartesian coordinate system.
        cs: CartesianCs,
    },
    /// A projected CRS.
    Projected {
        /// The geographic CRS the projection is defined on.
        base: GeographicBase,
        /// The defining conversion (method + parameters).
        conversion: ConversionRecord,
        /// The Cartesian coordinate system of the projected coordinates.
        cs: CartesianCs,
    },
}

// ===========================================================================
// Crs
// ===========================================================================

/// A coordinate reference system.
///
/// No `PartialEq`/`Eq`/`Hash`, on purpose, because equality of CRSs is a family
/// of questions, each answered by a named comparison
/// ([`Crs::same_identity`], [`Crs::same_datum`]). Key maps on
/// [`Crs::id`]; identity implements `Eq` and `Hash`.
#[derive(Clone, Debug)]
pub struct Crs {
    id: ObjectId,
    definition: CrsDefinition,
    extent: Option<Extent>,
    /// The registry status of the record this CRS came from; every path
    /// that is not the loader's builds current objects.
    status: crate::catalog::entry::Status,
    /// The record's name, for the deprecation line; None outside the
    /// loader, which renders the identity alone.
    record_name: Option<&'static str>,
    /// The identity of the catalog the CRS came from; None outside the
    /// loader, so core-only explanations keep their existing catalog
    /// version line.
    pub(crate) catalog: Option<&'static crate::catalog::CatalogIdentity>,
}

impl Crs {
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
        definition: CrsDefinition,
        extent: Option<Extent>,
    ) -> Self {
        Self {
            id,
            definition,
            extent,
            status: crate::catalog::entry::Status::Current,
            record_name: None,
            catalog: None,
        }
    }

    /// Attaches the loader's record context: the record's status, its
    /// name, and the catalog it came from.
    pub(crate) fn with_record_context(
        mut self,
        status: crate::catalog::entry::Status,
        record_name: Option<&'static str>,
        catalog: Option<&'static crate::catalog::CatalogIdentity>,
    ) -> Self {
        self.status = status;
        self.record_name = record_name;
        self.catalog = catalog;
        self
    }

    /// The registry status of the record this CRS came from; current for
    /// every CRS not built by a catalog lookup.
    #[must_use]
    pub fn status(&self) -> crate::catalog::entry::Status {
        self.status
    }

    /// The record's name, where the loader set one.
    pub(crate) fn record_name(&self) -> Option<&'static str> {
        self.record_name
    }

    /// Starts building a geographic CRS.
    #[must_use]
    pub const fn geographic(id: ObjectId, datum: GeodeticDatum, cs: EllipsoidalCs) -> CrsBuilder {
        CrsBuilder {
            id,
            definition: CrsDefinition::Geographic { datum, cs },
            extent: None,
        }
    }

    /// Starts building a geocentric CRS.
    #[must_use]
    pub const fn geocentric(id: ObjectId, datum: GeodeticDatum, cs: CartesianCs) -> CrsBuilder {
        CrsBuilder {
            id,
            definition: CrsDefinition::Geocentric { datum, cs },
            extent: None,
        }
    }

    /// Starts building a projected CRS.
    #[must_use]
    pub const fn projected(
        id: ObjectId,
        base: GeographicBase,
        conversion: ConversionRecord,
        cs: CartesianCs,
    ) -> CrsBuilder {
        CrsBuilder {
            id,
            definition: CrsDefinition::Projected {
                base,
                conversion,
                cs,
            },
            extent: None,
        }
    }

    /// The CRS's identity.
    #[must_use]
    pub const fn id(&self) -> &ObjectId {
        &self.id
    }

    /// The CRS's kind and defining parts.
    #[must_use]
    pub fn definition(&self) -> &CrsDefinition {
        &self.definition
    }

    /// The area-of-use extent, when one is recorded.
    #[must_use]
    pub fn extent(&self) -> Option<&Extent> {
        self.extent.as_ref()
    }

    /// The CRS's datum; for a projected CRS, the base's datum.
    ///
    /// (Every CRS kind carries a datum; any kind added to the
    /// non-exhaustive [`CrsDefinition`] will extend this match in the same
    /// change, since within this crate the match is exhaustive.)
    #[must_use]
    pub fn datum(&self) -> &GeodeticDatum {
        match &self.definition {
            CrsDefinition::Geographic { datum, .. } | CrsDefinition::Geocentric { datum, .. } => {
                datum
            }
            CrsDefinition::Projected { base, .. } => base.datum(),
        }
    }

    /// Named comparison. Do these two CRSs carry the same identity
    /// (authority and code both equal)?
    ///
    /// Identity equality says nothing about definitional equivalence:
    /// EPSG:4326 and OGC:CRS84 share a datum and differ only in axis
    /// order, yet are different identities.
    #[must_use]
    pub fn same_identity(&self, other: &Crs) -> bool {
        self.id == other.id
    }

    /// Named comparison. Do these two CRSs identify the same reference
    /// frame? See [`GeodeticDatum::same_frame_identity`] for the
    /// vocabulary and its ensemble-awareness.
    #[must_use]
    pub fn same_datum(&self, target: &Crs) -> DatumSameness {
        self.datum().same_frame_identity(target.datum())
    }
}

/// Builder for [`Crs`]; obtained from [`Crs::geographic`],
/// [`Crs::geocentric`], or [`Crs::projected`].
#[derive(Clone, Debug)]
pub struct CrsBuilder {
    id: ObjectId,
    definition: CrsDefinition,
    extent: Option<Extent>,
}

impl CrsBuilder {
    /// Records the CRS's area-of-use extent.
    // Not `const`: the multi-box extent kind carries owned storage, so
    // assigning over the slot evaluates a destructor, which stable
    // `const` evaluation refuses.
    #[must_use]
    pub fn extent(mut self, extent: Extent) -> Self {
        self.extent = Some(extent);
        self
    }

    /// Finishes construction.
    ///
    /// Every component was validated at its own construction (coordinate
    /// systems, datum, extent, conversion parameters), so no value can
    /// reach this point invalid; `build` is fallible by contract so that
    /// cross-component validation can be added without changing any
    /// caller.
    ///
    /// # Errors
    ///
    /// No error is produced; see above.
    // Fallible-by-contract (uniform validated construction path), so the
    // always-Ok body is intentional:
    #[allow(clippy::unnecessary_wraps)]
    pub fn build(self) -> Result<Crs, ConstructionError> {
        Ok(Crs {
            id: self.id,
            definition: self.definition,
            extent: self.extent,
            status: crate::catalog::entry::Status::Current,
            record_name: None,
            catalog: None,
        })
    }
}

/// The shared parameter validator; one `const fn` for both construction
/// paths, so they cannot drift.
const fn validate_conversion_parameter(name: &str, value: f64) -> Result<(), ConstructionError> {
    if name.is_empty() {
        return Err(ConstructionError::InvalidText {
            field: "conversion parameter name",
            reason: "must not be empty",
        });
    }
    if !value.is_finite() {
        return Err(ConstructionError::NonFiniteValue {
            field: "conversion parameter value",
        });
    }
    Ok(())
}
