// src/catalog/record.rs

//! The catalog record schema.
//!
//! A record is plain `'static` data in the registry's own terms: identities
//! as authority name and code; names and axis names verbatim; every numeric
//! value as the registry's decimal digits with its unit code; deprecation
//! with its successors; and grid file names verbatim. No binary `f64` holds
//! a registry value anywhere in a record; the engine parses a decimal value
//! once, correctly rounded, when it loads the record.
//!
//! Records grow by optional fields. Every struct here is `#[non_exhaustive]`
//! and is built through its `new` constructor, which takes the required
//! fields, plus one `with_` setter per optional field, all `const`, so a
//! field added later is additive for every producer. Fields stay public
//! for reading.
//!
//! The validators in [`crate::catalog::validate`] apply the same rules at
//! compile time in a data crate's `const` assertions and at lookup in the
//! engine's loader.

use crate::catalog::source::CatalogIdentity;

// ===========================================================================
// Identity and decimal text
// ===========================================================================

/// A registry identity: authority name and numeric code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct RecordId {
    /// The authority's name (`"EPSG"`, say).
    pub authority: &'static str,
    /// The code within the authority's namespace.
    pub code: u32,
}

impl RecordId {
    /// Builds an identity from an authority name and a code.
    #[must_use]
    pub const fn new(authority: &'static str, code: u32) -> Self {
        Self { authority, code }
    }
}

impl core::fmt::Display for RecordId {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}:{}", self.authority, self.code)
    }
}

/// A registry value carried as the registry's own decimal text.
///
/// Grammar: an optional `-`, digits, an optional `.` with optional
/// fraction digits (the registry prints some whole numbers as `1.`), and
/// an optional exponent (`E` or `e`, an optional sign, then digits).
/// Never a binary `f64`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct DecimalValue {
    /// The decimal digits, verbatim from the registry.
    pub digits: &'static str,
}

impl DecimalValue {
    /// Wraps the registry's decimal text. The grammar is checked by the
    /// validators, not here, so an invalid text is reported against its
    /// record rather than at the wrapping site.
    #[must_use]
    pub const fn new(digits: &'static str) -> Self {
        Self { digits }
    }
}

// ===========================================================================
// Status, extent, usage, and provenance
// ===========================================================================

/// The deprecation trail (GN 7-1 section 4.7): a deprecated record may
/// name several replacements, or none. Supersession (section 4.8) is a
/// different status of a valid record; it can be added later as a variant.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum RecordStatus {
    /// The record is current.
    Current,
    /// The record is deprecated.
    Deprecated {
        /// The replacement records the trail names; possibly none.
        successors: &'static [RecordId],
        /// The registry's stated reason, where it gives one.
        reason: Option<&'static str>,
        /// The trail's date as ISO 8601 text, as the trail states it.
        date: Option<&'static str>,
    },
}

/// The registry's extent (GN 7-1 section 4.9): name, description, and
/// the approximate WGS 84 bounding box. A box straddling 180 degrees has
/// west greater than east.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ExtentRecord {
    /// The extent's identity.
    pub id: RecordId,
    /// The extent's name, verbatim.
    pub name: &'static str,
    /// The extent's description, verbatim; possibly empty.
    pub description: &'static str,
    /// The west edge, in degrees.
    pub west_deg: DecimalValue,
    /// The south edge, in degrees.
    pub south_deg: DecimalValue,
    /// The east edge, in degrees.
    pub east_deg: DecimalValue,
    /// The north edge, in degrees.
    pub north_deg: DecimalValue,
}

impl ExtentRecord {
    /// Builds an extent record from its required fields.
    #[must_use]
    pub const fn new(
        id: RecordId,
        name: &'static str,
        description: &'static str,
        west_deg: DecimalValue,
        south_deg: DecimalValue,
        east_deg: DecimalValue,
        north_deg: DecimalValue,
    ) -> Self {
        Self {
            id,
            name,
            description,
            west_deg,
            south_deg,
            east_deg,
            north_deg,
        }
    }
}

/// One usage (GN 7-1 section 4.9): a scope and an extent. Datums, CRSs,
/// and operations may carry several.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct UsageRecord {
    /// The usage's scope, verbatim.
    pub scope: &'static str,
    /// The usage's extent.
    pub extent: ExtentRecord,
}

impl UsageRecord {
    /// Builds a usage from its scope and extent.
    #[must_use]
    pub const fn new(scope: &'static str, extent: ExtentRecord) -> Self {
        Self { scope, extent }
    }
}

/// Provenance carried verbatim (GN 7-1 section 4.6). Remarks carry facts
/// the explanations need, such as realization caveats.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Provenance {
    /// The registry's remarks, where it gives any.
    pub remarks: Option<&'static str>,
    /// The registry's information source, where it gives one.
    pub information_source: Option<&'static str>,
}

impl Provenance {
    /// No provenance text, the empty starting value.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            remarks: None,
            information_source: None,
        }
    }

    /// Sets the remarks.
    #[must_use]
    pub const fn with_remarks(mut self, remarks: &'static str) -> Self {
        self.remarks = Some(remarks);
        self
    }

    /// Sets the information source.
    #[must_use]
    pub const fn with_information_source(mut self, information_source: &'static str) -> Self {
        self.information_source = Some(information_source);
        self
    }
}

// ===========================================================================
// Units
// ===========================================================================

/// The measurement kind of a unit record.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum UnitKindRecord {
    /// An angle.
    Angular,
    /// A length.
    Linear,
    /// A dimensionless scale.
    Scale,
    /// A time.
    Time,
}

/// How a unit record's values convert, or pack.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum UnitFactor {
    /// The registry's factor to the base unit, as numerator over
    /// denominator.
    Ratio {
        /// The factor's numerator, as decimal text.
        numerator: DecimalValue,
        /// The factor's denominator, as decimal text.
        denominator: DecimalValue,
    },
    /// A sexagesimal pseudo-unit: no factor; values decode by
    /// [`crate::unit::Packing`] from their decimal digits.
    Sexagesimal(crate::unit::Packing),
}

/// A unit of measure record.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct UnitRecord {
    /// The unit's identity.
    pub id: RecordId,
    /// The unit's name, verbatim.
    pub name: &'static str,
    /// The unit's measurement kind.
    pub kind: UnitKindRecord,
    /// The unit's factor, or its sexagesimal packing.
    pub factor: UnitFactor,
    /// The record's status.
    pub status: RecordStatus,
}

impl UnitRecord {
    /// Builds a unit record from its required fields; optional fields
    /// start at their empty values ([`RecordStatus::Current`]).
    #[must_use]
    pub const fn new(
        id: RecordId,
        name: &'static str,
        kind: UnitKindRecord,
        factor: UnitFactor,
    ) -> Self {
        Self {
            id,
            name,
            kind,
            factor,
            status: RecordStatus::Current,
        }
    }

    /// Sets the record's status.
    #[must_use]
    pub const fn with_status(mut self, status: RecordStatus) -> Self {
        self.status = status;
        self
    }
}

// ===========================================================================
// Ellipsoids and prime meridians
// ===========================================================================

/// The registry's second defining ellipsoid parameter (GN 7-1 section
/// 2.2.5): inverse flattening or the semi-minor axis, or a sphere.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum EllipsoidShape {
    /// The inverse flattening.
    InverseFlattening(DecimalValue),
    /// The semi-minor axis, in the same unit as the semi-major axis.
    SemiMinor(DecimalValue),
    /// A sphere.
    Sphere,
}

/// A reference ellipsoid record.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct EllipsoidRecord {
    /// The ellipsoid's identity.
    pub id: RecordId,
    /// The ellipsoid's name, verbatim.
    pub name: &'static str,
    /// The semi-major axis, as decimal text in [`Self::unit`].
    pub semi_major: DecimalValue,
    /// The unit of the semi-major axis (and of a semi-minor axis).
    pub unit: RecordId,
    /// The second defining parameter.
    pub shape: EllipsoidShape,
    /// The record's status.
    pub status: RecordStatus,
}

impl EllipsoidRecord {
    /// Builds an ellipsoid record from its required fields.
    #[must_use]
    pub const fn new(
        id: RecordId,
        name: &'static str,
        semi_major: DecimalValue,
        unit: RecordId,
        shape: EllipsoidShape,
    ) -> Self {
        Self {
            id,
            name,
            semi_major,
            unit,
            shape,
            status: RecordStatus::Current,
        }
    }

    /// Sets the record's status.
    #[must_use]
    pub const fn with_status(mut self, status: RecordStatus) -> Self {
        self.status = status;
        self
    }
}

/// A prime meridian record.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct PrimeMeridianRecord {
    /// The prime meridian's identity.
    pub id: RecordId,
    /// The prime meridian's name, verbatim.
    pub name: &'static str,
    /// The longitude from Greenwich, as decimal text in [`Self::unit`].
    pub greenwich_longitude: DecimalValue,
    /// The unit of the longitude.
    pub unit: RecordId,
    /// The record's status.
    pub status: RecordStatus,
}

impl PrimeMeridianRecord {
    /// Builds a prime meridian record from its required fields.
    #[must_use]
    pub const fn new(
        id: RecordId,
        name: &'static str,
        greenwich_longitude: DecimalValue,
        unit: RecordId,
    ) -> Self {
        Self {
            id,
            name,
            greenwich_longitude,
            unit,
            status: RecordStatus::Current,
        }
    }

    /// Sets the record's status.
    #[must_use]
    pub const fn with_status(mut self, status: RecordStatus) -> Self {
        self.status = status;
        self
    }
}

// ===========================================================================
// Datums
// ===========================================================================

/// The ensemble payload of a datum record that names a datum ensemble.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct EnsembleRecord {
    /// The ensemble accuracy, in meters, as decimal text.
    pub accuracy_m: DecimalValue,
    /// The member frames. The slice may be empty in the record; the
    /// loader refuses an empty member list loudly.
    pub members: &'static [RecordId],
}

impl EnsembleRecord {
    /// Builds an ensemble payload.
    #[must_use]
    pub const fn new(accuracy_m: DecimalValue, members: &'static [RecordId]) -> Self {
        Self {
            accuracy_m,
            members,
        }
    }
}

/// A geodetic datum (reference frame or datum ensemble) record.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct DatumRecord {
    /// The datum's identity.
    pub id: RecordId,
    /// The datum's name, verbatim.
    pub name: &'static str,
    /// The datum's ellipsoid, by identity.
    pub ellipsoid: RecordId,
    /// The datum's prime meridian, by identity.
    pub prime_meridian: RecordId,
    /// The frame reference epoch of a dynamic frame, as a decimal year.
    pub frame_epoch: Option<DecimalValue>,
    /// The ensemble payload, when this identity names a datum ensemble.
    pub ensemble: Option<EnsembleRecord>,
    /// The record's usages (GN 7-1 section 4.9); possibly none.
    pub usages: &'static [UsageRecord],
    /// The record's provenance (GN 7-1 section 4.6).
    pub provenance: Provenance,
    /// The record's status.
    pub status: RecordStatus,
}

impl DatumRecord {
    /// Builds a datum record from its required fields; optional fields
    /// start at their empty values.
    #[must_use]
    pub const fn new(
        id: RecordId,
        name: &'static str,
        ellipsoid: RecordId,
        prime_meridian: RecordId,
    ) -> Self {
        Self {
            id,
            name,
            ellipsoid,
            prime_meridian,
            frame_epoch: None,
            ensemble: None,
            usages: &[],
            provenance: Provenance::none(),
            status: RecordStatus::Current,
        }
    }

    /// Sets the frame reference epoch of a dynamic frame.
    #[must_use]
    pub const fn with_frame_epoch(mut self, frame_epoch: DecimalValue) -> Self {
        self.frame_epoch = Some(frame_epoch);
        self
    }

    /// Sets the ensemble payload.
    #[must_use]
    pub const fn with_ensemble(mut self, ensemble: EnsembleRecord) -> Self {
        self.ensemble = Some(ensemble);
        self
    }

    /// Sets the record's usages.
    #[must_use]
    pub const fn with_usages(mut self, usages: &'static [UsageRecord]) -> Self {
        self.usages = usages;
        self
    }

    /// Sets the record's provenance.
    #[must_use]
    pub const fn with_provenance(mut self, provenance: Provenance) -> Self {
        self.provenance = provenance;
        self
    }

    /// Sets the record's status.
    #[must_use]
    pub const fn with_status(mut self, status: RecordStatus) -> Self {
        self.status = status;
        self
    }
}

// ===========================================================================
// Coordinate reference systems
// ===========================================================================

/// One axis of a CRS record (GN 7-1 sections 2.2.3 and 5.1).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct AxisRecord {
    /// The axis name.
    pub name: &'static str,
    /// The axis abbreviation.
    pub abbreviation: &'static str,
    /// The registry's orientation text, `"north"`, say.
    pub orientation: &'static str,
    /// The axis order, 1-based, as the registry states it.
    pub order: u8,
    /// The axis unit by identity.
    pub unit: RecordId,
}

impl AxisRecord {
    /// Builds an axis record.
    #[must_use]
    pub const fn new(
        name: &'static str,
        abbreviation: &'static str,
        orientation: &'static str,
        order: u8,
        unit: RecordId,
    ) -> Self {
        Self {
            name,
            abbreviation,
            orientation,
            order,
            unit,
        }
    }
}

/// The kind of a CRS record. Vertical, compound, engineering, and derived
/// CRSs are excluded by D69.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum CrsKindRecord {
    /// A geographic 2D CRS.
    Geographic2D,
    /// A geographic 3D CRS.
    Geographic3D,
    /// A geocentric CRS.
    Geocentric,
    /// A projected CRS.
    Projected,
}

/// A coordinate reference system record.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct CrsRecord {
    /// The CRS's identity.
    pub id: RecordId,
    /// The CRS's name, verbatim.
    pub name: &'static str,
    /// The CRS's kind.
    pub kind: CrsKindRecord,
    /// The datum, for geographic and geocentric CRSs.
    pub datum: Option<RecordId>,
    /// The base CRS, for projected CRSs.
    pub base_crs: Option<RecordId>,
    /// The defining conversion, for projected CRSs.
    pub conversion: Option<RecordId>,
    /// The axes, in registry order.
    pub axes: &'static [AxisRecord],
    /// The record's usages; possibly none.
    pub usages: &'static [UsageRecord],
    /// The record's provenance.
    pub provenance: Provenance,
    /// The record's status.
    pub status: RecordStatus,
}

impl CrsRecord {
    /// Builds a CRS record from its required fields. Exactly one of
    /// [`Self::with_datum`] (geographic and geocentric kinds) and
    /// [`Self::with_base`] (the projected kind) must follow; the
    /// validators enforce which.
    #[must_use]
    pub const fn new(
        id: RecordId,
        name: &'static str,
        kind: CrsKindRecord,
        axes: &'static [AxisRecord],
    ) -> Self {
        Self {
            id,
            name,
            kind,
            datum: None,
            base_crs: None,
            conversion: None,
            axes,
            usages: &[],
            provenance: Provenance::none(),
            status: RecordStatus::Current,
        }
    }

    /// Sets the datum of a geographic or geocentric CRS.
    #[must_use]
    pub const fn with_datum(mut self, datum: RecordId) -> Self {
        self.datum = Some(datum);
        self
    }

    /// Sets the base CRS and defining conversion of a projected CRS.
    #[must_use]
    pub const fn with_base(mut self, base_crs: RecordId, conversion: RecordId) -> Self {
        self.base_crs = Some(base_crs);
        self.conversion = Some(conversion);
        self
    }

    /// Sets the record's usages.
    #[must_use]
    pub const fn with_usages(mut self, usages: &'static [UsageRecord]) -> Self {
        self.usages = usages;
        self
    }

    /// Sets the record's provenance.
    #[must_use]
    pub const fn with_provenance(mut self, provenance: Provenance) -> Self {
        self.provenance = provenance;
        self
    }

    /// Sets the record's status.
    #[must_use]
    pub const fn with_status(mut self, status: RecordStatus) -> Self {
        self.status = status;
        self
    }
}

// ===========================================================================
// Coordinate operations
// ===========================================================================

/// One operation parameter's value: a decimal value with its unit, or a
/// file reference carried verbatim (GN 7-1 sections 2.3.3 and 5.2.2).
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum ParameterValue {
    /// A decimal value with its unit.
    Value {
        /// The value, as decimal text.
        value: DecimalValue,
        /// The value's unit, by identity.
        unit: RecordId,
    },
    /// The registry's file name verbatim; never the file.
    File(&'static str),
    /// The registry states the value as another entity's code (GN 7-1:
    /// a parameter whose value is an EPSG code, such as an
    /// interpolation CRS), carried as that identity. A step that needs
    /// a measure refuses it with a typed reason.
    Reference(RecordId),
}

/// One operation parameter record.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct ParameterRecord {
    /// The parameter's identity.
    pub id: RecordId,
    /// The parameter's published name, verbatim.
    pub name: &'static str,
    /// The parameter's value.
    pub value: ParameterValue,
    /// The parameter-usage flag: reverse the sign for the reverse
    /// operation (GN 7-1 sections 2.3.5 and 5.2.3). Stated only when the
    /// method is reversible; `false` otherwise.
    pub sign_reversal: bool,
}

impl ParameterRecord {
    /// Builds a parameter record; the sign-reversal flag starts `false`.
    #[must_use]
    pub const fn new(id: RecordId, name: &'static str, value: ParameterValue) -> Self {
        Self {
            id,
            name,
            value,
            sign_reversal: false,
        }
    }

    /// Sets the sign-reversal flag.
    #[must_use]
    pub const fn with_sign_reversal(mut self, sign_reversal: bool) -> Self {
        self.sign_reversal = sign_reversal;
        self
    }
}

/// Whether an operation record is a conversion or a transformation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum OperationKindRecord {
    /// A conversion, which changes representation, never datum.
    Conversion,
    /// A transformation, which changes the reference frame.
    Transformation,
}

/// A coordinate operation record.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct OperationRecord {
    /// The operation's identity.
    pub id: RecordId,
    /// The operation's name, verbatim.
    pub name: &'static str,
    /// The operation's kind.
    pub kind: OperationKindRecord,
    /// The operation method, by identity.
    pub method: RecordId,
    /// The method's name, verbatim.
    pub method_name: &'static str,
    /// The source CRS, for transformations.
    pub source_crs: Option<RecordId>,
    /// The target CRS, for transformations.
    pub target_crs: Option<RecordId>,
    /// The parameters, in registry order.
    pub parameters: &'static [ParameterRecord],
    /// The method's reversibility flag (GN 7-1 section 5.2.3):
    /// reversibility is an attribute of the method, copied onto each
    /// operation.
    pub method_reversible: bool,
    /// The stated accuracy in meters; absent where the registry states
    /// none. Zero is the registry's statement that the operation is
    /// exact, as it is for prime-meridian shifts.
    pub accuracy_m: Option<DecimalValue>,
    /// The transformation version (GN 7-1 section 5.2.4).
    pub version: Option<&'static str>,
    /// The transformation variant (GN 7-1 section 5.2.4).
    pub variant: Option<u32>,
    /// The record's usages; possibly none.
    pub usages: &'static [UsageRecord],
    /// The record's provenance.
    pub provenance: Provenance,
    /// The record's status.
    pub status: RecordStatus,
}

impl OperationRecord {
    /// Builds an operation record from its required fields; optional
    /// fields start at their empty values.
    #[must_use]
    pub const fn new(
        id: RecordId,
        name: &'static str,
        kind: OperationKindRecord,
        method: RecordId,
        method_name: &'static str,
        parameters: &'static [ParameterRecord],
        method_reversible: bool,
    ) -> Self {
        Self {
            id,
            name,
            kind,
            method,
            method_name,
            source_crs: None,
            target_crs: None,
            parameters,
            method_reversible,
            accuracy_m: None,
            version: None,
            variant: None,
            usages: &[],
            provenance: Provenance::none(),
            status: RecordStatus::Current,
        }
    }

    /// Sets a transformation's source and target CRSs.
    #[must_use]
    pub const fn with_crs_pair(mut self, source_crs: RecordId, target_crs: RecordId) -> Self {
        self.source_crs = Some(source_crs);
        self.target_crs = Some(target_crs);
        self
    }

    /// Sets the stated accuracy, in meters.
    #[must_use]
    pub const fn with_accuracy_m(mut self, accuracy_m: DecimalValue) -> Self {
        self.accuracy_m = Some(accuracy_m);
        self
    }

    /// Sets the transformation version.
    #[must_use]
    pub const fn with_version(mut self, version: &'static str) -> Self {
        self.version = Some(version);
        self
    }

    /// Sets the transformation variant.
    #[must_use]
    pub const fn with_variant(mut self, variant: u32) -> Self {
        self.variant = Some(variant);
        self
    }

    /// Sets the record's usages.
    #[must_use]
    pub const fn with_usages(mut self, usages: &'static [UsageRecord]) -> Self {
        self.usages = usages;
        self
    }

    /// Sets the record's provenance.
    #[must_use]
    pub const fn with_provenance(mut self, provenance: Provenance) -> Self {
        self.provenance = provenance;
        self
    }

    /// Sets the record's status.
    #[must_use]
    pub const fn with_status(mut self, status: RecordStatus) -> Self {
        self.status = status;
        self
    }
}

// ===========================================================================
// One catalog's tables
// ===========================================================================

/// One catalog's tables, each sorted strictly by `(authority, code)`
/// (authority names by bytes, then codes by value), with the catalog's
/// identity.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct CatalogTables {
    /// The catalog's identity.
    pub identity: CatalogIdentity,
    /// The unit records.
    pub units: &'static [UnitRecord],
    /// The ellipsoid records.
    pub ellipsoids: &'static [EllipsoidRecord],
    /// The prime meridian records.
    pub prime_meridians: &'static [PrimeMeridianRecord],
    /// The datum records.
    pub datums: &'static [DatumRecord],
    /// The CRS records.
    pub crss: &'static [CrsRecord],
    /// The coordinate operation records.
    pub operations: &'static [OperationRecord],
}

impl CatalogTables {
    /// Builds a catalog's tables.
    #[must_use]
    pub const fn new(
        identity: CatalogIdentity,
        units: &'static [UnitRecord],
        ellipsoids: &'static [EllipsoidRecord],
        prime_meridians: &'static [PrimeMeridianRecord],
        datums: &'static [DatumRecord],
        crss: &'static [CrsRecord],
        operations: &'static [OperationRecord],
    ) -> Self {
        Self {
            identity,
            units,
            ellipsoids,
            prime_meridians,
            datums,
            crss,
            operations,
        }
    }
}
