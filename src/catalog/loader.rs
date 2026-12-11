// src/catalog/loader.rs

//! The loader: validated engine objects from records, on lookup.
//!
//! Every object is built through its public validated constructor, so the
//! loader can never produce a value the constructors would refuse (D68).
//! A decimal value is parsed once, correctly rounded, through core's
//! `str::parse::<f64>` (Terms of Use Table 1 row 9); a sexagesimal value
//! is decoded from its decimal digits, never from a binary `f64` (D82).
//! A constructor refusal maps to a [`RecordError`] carrying the record's
//! code, a typed backstop the data crate's compile-time assertions prove
//! unreachable for a released catalog.
//!
//! # Values stated in a method's own unit pass verbatim
//!
//! A Helmert parameter stated in the method's own unit (meters, EPSG:9104
//! arc-seconds, EPSG:9202 parts per million) passes through with no
//! arithmetic, so the registry's digits reach the kernel after exactly
//! one rounding, the parse. A parameter stated in any other unit converts
//! through the engine's unit model, with each conversion's roundings
//! documented at its site.

use alloc::vec::Vec;

use crate::authority::ObjectId;
use crate::axis::{Axis, AxisDirection, CartesianCs, EllipsoidalCs};
use crate::catalog::entry::{Entry, Status};
use crate::catalog::record::{
    AxisRecord, CatalogTables, CrsKindRecord, CrsRecord, DatumRecord, DecimalValue,
    EllipsoidRecord, EllipsoidShape, OperationKindRecord, OperationRecord, ParameterValue,
    PrimeMeridianRecord, RecordId, UnitFactor, UnitKindRecord, UnitRecord, UsageRecord,
};
use crate::catalog::source::{LookupError, entry_status, record_object_id};
use crate::catalog::validate::{RecordError, RecordKind};
use crate::crs::{ConversionParameter, ConversionRecord, Crs, GeographicBase};
use crate::datum::{EnsembleInfo, Epoch, GeodeticDatum};
use crate::ellipsoid::Ellipsoid;
use crate::extent::{Extent, GeographicBbox};
use crate::method::{
    GeocentricTranslationsParams, HelmertSevenParams, Method, PipelineConstructionError, Step,
};
use crate::prime_meridian::PrimeMeridian;
use crate::unit::{Unit, decode_sexagesimal};

// ===========================================================================
// Shared helpers
// ===========================================================================

/// One record-shaped error, with the record's own kind and code.
fn load_err(kind: RecordKind, code: u32, field: &'static str, rule: &'static str) -> RecordError {
    RecordError::new(kind, code, field, rule)
}

/// One correctly rounded parse of a grammar-validated decimal text.
fn decimal(kind: RecordKind, code: u32, v: DecimalValue) -> Result<f64, RecordError> {
    match v.digits.parse::<f64>() {
        Ok(value) if value.is_finite() => Ok(value),
        // The grammar admits texts whose value overflows f64; those are
        // not representable coordinates or factors, so they refuse.
        _ => Err(load_err(
            kind,
            code,
            "decimal value",
            "must parse to a finite number",
        )),
    }
}

/// The engine identity of a record identity; the validators proved the
/// authority name convertible.
fn object_id(kind: RecordKind, code: u32, id: &RecordId) -> Result<ObjectId, RecordError> {
    record_object_id(id)
        .ok_or_else(|| load_err(kind, code, "authority", "must carry a valid authority name"))
}

/// The unit record a reference names.
fn unit_record<'t>(
    t: &'t CatalogTables,
    kind: RecordKind,
    code: u32,
    id: &RecordId,
) -> Result<&'t UnitRecord, RecordError> {
    t.units
        .iter()
        .find(|unit| unit.id == *id)
        .ok_or_else(|| load_err(kind, code, "unit", "must exist in the unit table"))
}

/// The registry's print of pi: the numerator every pi-based angular
/// unit states for its factor to radians (GN 7-1 defines angle factors
/// as pi-based; the degree is pi/180 radians by definition). The print
/// carries pi to fifteen digits, so evaluating it as a decimal would
/// land the factor a few ulps from the correctly rounded value.
const REGISTRY_PI: &str = "3.14159265358979";

/// A grammar-valid decimal text as an exact pair: the value is
/// `mantissa` times ten to `exponent`, with no rounding. `None` for a
/// negative text or a mantissa past `u128`.
fn decimal_exact(text: &str) -> Option<(u128, i64)> {
    let bytes = text.as_bytes();
    if bytes.first() == Some(&b'-') {
        return None;
    }
    let mut mantissa: u128 = 0;
    let mut exponent: i64 = 0;
    let mut seen_dot = false;
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            digit @ b'0'..=b'9' => {
                mantissa = mantissa
                    .checked_mul(10)?
                    .checked_add(u128::from(digit - b'0'))?;
                if seen_dot {
                    exponent -= 1;
                }
            }
            b'.' => seen_dot = true,
            b'e' | b'E' => {
                let stated: i64 = text[index + 1..].parse().ok()?;
                exponent += stated;
                break;
            }
            _ => return None,
        }
        index += 1;
    }
    Some((mantissa, exponent))
}

/// Whether a folded integer is exactly a `f64`.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
fn exactly_f64(value: u128) -> Option<f64> {
    let as_float = value as f64;
    if as_float.is_finite() && as_float >= 0.0 && as_float as u128 == value {
        Some(as_float)
    } else {
        None
    }
}

/// A unit record's factor to its base unit, evaluated as one correctly
/// rounded division. Each digit string is an integer times a power of
/// ten, exactly; the powers fold into one side, and the two folded
/// integers, each exactly representable, divide once, so the quotient
/// is the correctly rounded value of the stated ratio (P8: the ratio is
/// the definition; its evaluation order is implementation, and this
/// order has one rounding where separate parses have two; the US survey
/// foot's 12 over 39.37 is the measured case, one ulp apart). On an
/// angular unit, a numerator equal to the registry's print of pi is
/// evaluated as pi itself: the unit's definition is pi over the
/// denominator, and the print renders pi to fifteen digits. A ratio
/// that cannot fold exactly refuses with a typed reason, never a
/// silent second rounding; every ratio in the shipped registry folds. A
/// sexagesimal pseudo-unit has no factor and refuses here.
fn unit_factor(kind: RecordKind, code: u32, record: &UnitRecord) -> Result<f64, RecordError> {
    match &record.factor {
        UnitFactor::Ratio {
            numerator,
            denominator,
        } => {
            let unfoldable = || load_err(kind, code, "factor", "must fold to one exact division");
            if matches!(record.kind, UnitKindRecord::Angular) && numerator.digits == REGISTRY_PI {
                let denominator = decimal(kind, code, *denominator)?;
                return Ok(core::f64::consts::PI / denominator);
            }
            let (numerator_mantissa, numerator_exponent) =
                decimal_exact(numerator.digits).ok_or_else(unfoldable)?;
            let (denominator_mantissa, denominator_exponent) =
                decimal_exact(denominator.digits).ok_or_else(unfoldable)?;
            let shift = numerator_exponent - denominator_exponent;
            let power = u32::try_from(shift.unsigned_abs()).map_err(|_| unfoldable())?;
            let scale = 10_u128.checked_pow(power).ok_or_else(unfoldable)?;
            let (scaled_numerator, scaled_denominator) = if shift >= 0 {
                (
                    numerator_mantissa.checked_mul(scale),
                    Some(denominator_mantissa),
                )
            } else {
                (
                    Some(numerator_mantissa),
                    denominator_mantissa.checked_mul(scale),
                )
            };
            let scaled_numerator =
                exactly_f64(scaled_numerator.ok_or_else(unfoldable)?).ok_or_else(unfoldable)?;
            let scaled_denominator =
                exactly_f64(scaled_denominator.ok_or_else(unfoldable)?).ok_or_else(unfoldable)?;
            Ok(scaled_numerator / scaled_denominator)
        }
        UnitFactor::Sexagesimal(_) => Err(load_err(
            kind,
            code,
            "unit",
            "a sexagesimal pseudo-unit has no factor; values decode from their digits",
        )),
    }
}

/// Loads a unit record as an engine unit through the public validated
/// constructors.
pub(crate) fn load_unit(t: &CatalogTables, r: &UnitRecord) -> Result<Unit, RecordError> {
    let _ = t;
    let kind = RecordKind::Unit;
    let code = r.id.code;
    let id = object_id(kind, code, &r.id)?;
    let factor = unit_factor(kind, code, r)?;
    let built = match r.kind {
        UnitKindRecord::Angular => Unit::angular(id, factor),
        UnitKindRecord::Linear => Unit::linear(id, factor),
        UnitKindRecord::Scale => Unit::scale(id, factor),
        UnitKindRecord::Time => Unit::time(id, factor),
    };
    built.map_err(|_| load_err(kind, code, "factor", "must be a positive finite factor"))
}

/// A numeric value in a named unit, as the engine consumes it: the value
/// parsed once, with its engine unit. A sexagesimal value decodes to
/// degrees and carries the degree unit.
fn value_with_unit(
    t: &CatalogTables,
    kind: RecordKind,
    code: u32,
    value: DecimalValue,
    unit_id: &RecordId,
) -> Result<(f64, Unit), LoadFailure> {
    let record = unit_record(t, kind, code, unit_id)?;
    if let UnitFactor::Sexagesimal(packing) = record.factor {
        // A value the packing refuses is the registry's own data, kept
        // verbatim in a valid record (the registry's recorded typos are
        // deprecated rows with out-of-range minutes); nothing can be
        // built from it, so the refusal is typed as not buildable,
        // never as an invalid record, whose absence the compile-time
        // assertions prove.
        let degrees = decode_sexagesimal(value.digits, packing).map_err(|error| {
            LoadFailure::NotBuildable(PipelineConstructionError::InvalidParameter {
                field: "sexagesimal value",
                reason: sexagesimal_reason(error),
            })
        })?;
        return Ok((degrees, crate::catalog::core::degree().clone()));
    }
    let parsed = decimal(kind, code, value)?;
    Ok((parsed, load_unit(t, record)?))
}

/// The static reason for a sexagesimal refusal.
fn sexagesimal_reason(error: crate::unit::SexagesimalError) -> &'static str {
    use crate::unit::SexagesimalError;
    match error {
        SexagesimalError::MinutesOutOfRange => "sexagesimal minutes must be below 60",
        SexagesimalError::SecondsOutOfRange => "sexagesimal seconds must be below 60",
        _ => "malformed sexagesimal text",
    }
}

// ===========================================================================
// Objects
// ===========================================================================

/// Loads an ellipsoid record through the public validated constructors,
/// with its semi-major axis (and any semi-minor axis) converted to meters
/// by the unit's factor, one multiplication.
pub(crate) fn load_ellipsoid(
    t: &CatalogTables,
    r: &EllipsoidRecord,
) -> Result<Ellipsoid, RecordError> {
    let kind = RecordKind::Ellipsoid;
    let code = r.id.code;
    let id = object_id(kind, code, &r.id)?;
    let unit = unit_record(t, kind, code, &r.unit)?;
    let meters_per_unit = unit_factor(kind, code, unit)?;
    let semi_major_m = decimal(kind, code, r.semi_major)? * meters_per_unit;
    let built = match r.shape {
        EllipsoidShape::InverseFlattening(value) => {
            Ellipsoid::from_inverse_flattening(id, semi_major_m, decimal(kind, code, value)?)
        }
        EllipsoidShape::SemiMinor(value) => {
            let semi_minor_m = decimal(kind, code, value)? * meters_per_unit;
            Ellipsoid::from_semi_minor(id, semi_major_m, semi_minor_m)
        }
        EllipsoidShape::Sphere => Ellipsoid::sphere(id, semi_major_m),
    };
    built.map_err(|_| load_err(kind, code, "defining parameters", "must build an ellipsoid"))
}

/// Loads a prime meridian record: the longitude parsed once (or decoded
/// from sexagesimal digits), stored with its unit as published.
pub(crate) fn load_prime_meridian(
    t: &CatalogTables,
    r: &PrimeMeridianRecord,
) -> Result<PrimeMeridian, LoadFailure> {
    let kind = RecordKind::PrimeMeridian;
    let code = r.id.code;
    let id = object_id(kind, code, &r.id)?;
    let (longitude, unit) = value_with_unit(t, kind, code, r.greenwich_longitude, &r.unit)?;
    PrimeMeridian::new(id, longitude, unit).map_err(|_| {
        LoadFailure::from(load_err(
            kind,
            code,
            "greenwich_longitude",
            "must build a prime meridian",
        ))
    })
}

/// Loads a datum record through the builder. An ensemble without a member
/// list refuses loudly (D25).
pub(crate) fn load_datum(t: &CatalogTables, r: &DatumRecord) -> Result<GeodeticDatum, LoadFailure> {
    let kind = RecordKind::Datum;
    let code = r.id.code;
    let id = object_id(kind, code, &r.id)?;
    let ellipsoid_record = t
        .ellipsoids
        .iter()
        .find(|e| e.id == r.ellipsoid)
        .ok_or_else(|| load_err(kind, code, "ellipsoid", "must exist in the ellipsoid table"))?;
    let prime_meridian_record = t
        .prime_meridians
        .iter()
        .find(|p| p.id == r.prime_meridian)
        .ok_or_else(|| {
            load_err(
                kind,
                code,
                "prime_meridian",
                "must exist in the prime meridian table",
            )
        })?;
    let ellipsoid = load_ellipsoid(t, ellipsoid_record)?;
    let prime_meridian = load_prime_meridian(t, prime_meridian_record)?;
    let mut builder = GeodeticDatum::new(id, ellipsoid, prime_meridian);
    if let Some(ensemble) = &r.ensemble {
        if ensemble.members.is_empty() {
            return Err(load_err(
                kind,
                code,
                "ensemble members",
                "must name the ensemble's members",
            )
            .into());
        }
        let accuracy_m = decimal(kind, code, ensemble.accuracy_m)?;
        let info = EnsembleInfo::new(accuracy_m).map_err(|_| {
            load_err(
                kind,
                code,
                "ensemble accuracy",
                "must be a positive finite figure",
            )
        })?;
        builder = builder.ensemble(info);
    }
    if let Some(epoch) = r.frame_epoch {
        let year = decimal(kind, code, epoch)?;
        let epoch = Epoch::new(year)
            .map_err(|_| load_err(kind, code, "frame_epoch", "must be a finite decimal year"))?;
        builder = builder.frame_epoch(epoch);
    }
    builder
        .build()
        .map_err(|_| LoadFailure::from(load_err(kind, code, "datum", "must build a datum")))
}

/// The axis direction a recognized orientation text loads as.
fn axis_direction(
    kind: RecordKind,
    code: u32,
    orientation: &str,
) -> Result<AxisDirection, RecordError> {
    Ok(match orientation {
        "north" => AxisDirection::North,
        "south" => AxisDirection::South,
        "east" => AxisDirection::East,
        "west" => AxisDirection::West,
        "up" => AxisDirection::Up,
        "down" => AxisDirection::Down,
        "geocentricX" => AxisDirection::GeocentricX,
        "geocentricY" => AxisDirection::GeocentricY,
        "geocentricZ" => AxisDirection::GeocentricZ,
        _ => {
            return Err(load_err(
                kind,
                code,
                "axis orientation",
                "must be a recognized text",
            ));
        }
    })
}

/// Loads a record's axes, in registry order.
fn load_axes(
    t: &CatalogTables,
    kind: RecordKind,
    code: u32,
    axes: &[AxisRecord],
) -> Result<Vec<Axis>, RecordError> {
    let mut built = Vec::with_capacity(axes.len());
    for axis in axes {
        let direction = axis_direction(kind, code, axis.orientation)?;
        let unit = load_unit(t, unit_record(t, kind, code, &axis.unit)?)?;
        built.push(Axis::new(direction, unit));
    }
    Ok(built)
}

/// The extent of a record's usages. None gives no extent, one
/// gives a single box, and several give the multi-box variant, in
/// registry order.
fn load_extent(
    kind: RecordKind,
    code: u32,
    usages: &[UsageRecord],
) -> Result<Option<Extent>, RecordError> {
    let mut boxes = Vec::with_capacity(usages.len());
    for usage in usages {
        let extent = &usage.extent;
        let west = decimal(kind, code, extent.west_deg)?;
        let south = decimal(kind, code, extent.south_deg)?;
        let east = decimal(kind, code, extent.east_deg)?;
        let north = decimal(kind, code, extent.north_deg)?;
        let bbox = GeographicBbox::new(west, south, east, north)
            .map_err(|_| load_err(kind, code, "extent", "must build a bounding box"))?;
        boxes.push(bbox);
    }
    Ok(match boxes.len() {
        0 => None,
        1 => boxes.pop().map(Extent::BoundingBox),
        _ => Some(Extent::Boxes(boxes)),
    })
}

/// The datum identity a CRS record resolves to: its own datum, or its
/// base's for a projected record.
fn datum_of_crs<'t>(
    t: &'t CatalogTables,
    kind: RecordKind,
    code: u32,
    r: &'t CrsRecord,
) -> Result<&'t RecordId, RecordError> {
    if let Some(datum) = &r.datum {
        return Ok(datum);
    }
    let base_id = r
        .base_crs
        .as_ref()
        .ok_or_else(|| load_err(kind, code, "datum", "must resolve through the record"))?;
    let base = t
        .crss
        .iter()
        .find(|crs| crs.id == *base_id)
        .ok_or_else(|| load_err(kind, code, "base_crs", "must exist in the CRS table"))?;
    base.datum
        .as_ref()
        .ok_or_else(|| load_err(kind, code, "base_crs", "must carry a datum"))
}

/// Loads a CRS record through the public builders, with its status, its
/// name, and the catalog identity carried inside the object.
pub(crate) fn load_crs(t: &'static CatalogTables, r: &CrsRecord) -> Result<Crs, LoadFailure> {
    let kind = RecordKind::Crs;
    let code = r.id.code;
    let id = object_id(kind, code, &r.id)?;
    let axes = load_axes(t, kind, code, r.axes)?;
    let builder = match r.kind {
        CrsKindRecord::Geographic2D | CrsKindRecord::Geographic3D => {
            let datum = load_named_datum(t, kind, code, r.datum.as_ref())?;
            let cs = EllipsoidalCs::new(axes)
                .map_err(|_| load_err(kind, code, "axes", "must build a coordinate system"))?;
            Crs::geographic(id, datum, cs)
        }
        CrsKindRecord::Geocentric => {
            let datum = load_named_datum(t, kind, code, r.datum.as_ref())?;
            let cs = CartesianCs::new(axes)
                .map_err(|_| load_err(kind, code, "axes", "must build a coordinate system"))?;
            Crs::geocentric(id, datum, cs)
        }
        CrsKindRecord::Projected => {
            let (base, conversion) = load_projection_parts(t, kind, code, r)?;
            let cs = CartesianCs::new(axes)
                .map_err(|_| load_err(kind, code, "axes", "must build a coordinate system"))?;
            Crs::projected(id, base, conversion, cs)
        }
    };
    let builder = match load_extent(kind, code, r.usages)? {
        Some(extent) => builder.extent(extent),
        None => builder,
    };
    let crs = builder
        .build()
        .map_err(|_| load_err(kind, code, "definition", "must build a CRS"))?;
    Ok(crs.with_record_context(entry_status(&r.status), Some(r.name), Some(&t.identity)))
}

fn load_named_datum(
    t: &CatalogTables,
    kind: RecordKind,
    code: u32,
    id: Option<&RecordId>,
) -> Result<GeodeticDatum, LoadFailure> {
    let id = id.ok_or_else(|| load_err(kind, code, "datum", "is required for this kind"))?;
    let record = t
        .datums
        .iter()
        .find(|datum| datum.id == *id)
        .ok_or_else(|| load_err(kind, code, "datum", "must exist in the datum table"))?;
    load_datum(t, record)
}

/// The geographic base and defining conversion of a projected record.
fn load_projection_parts(
    t: &CatalogTables,
    kind: RecordKind,
    code: u32,
    r: &CrsRecord,
) -> Result<(GeographicBase, ConversionRecord), LoadFailure> {
    let base_id = r
        .base_crs
        .as_ref()
        .ok_or_else(|| load_err(kind, code, "base_crs", "is required for this kind"))?;
    let base_record = t
        .crss
        .iter()
        .find(|crs| crs.id == *base_id)
        .ok_or_else(|| load_err(kind, code, "base_crs", "must exist in the CRS table"))?;
    let base_datum = load_named_datum(t, kind, code, base_record.datum.as_ref())?;
    let base_axes = load_axes(t, kind, code, base_record.axes)?;
    let base_cs = EllipsoidalCs::new(base_axes).map_err(|_| {
        load_err(
            kind,
            code,
            "base_crs",
            "must carry a geographic coordinate system",
        )
    })?;
    let base = GeographicBase::new(object_id(kind, code, base_id)?, base_datum, base_cs);
    let conversion_id = r
        .conversion
        .as_ref()
        .ok_or_else(|| load_err(kind, code, "conversion", "is required for this kind"))?;
    let conversion_record = t
        .operations
        .iter()
        .find(|operation| operation.id == *conversion_id)
        .ok_or_else(|| {
            load_err(
                kind,
                code,
                "conversion",
                "must exist in the operation table",
            )
        })?;
    let conversion = load_conversion_record(t, kind, code, conversion_record)?;
    Ok((base, conversion))
}

/// A defining conversion's method and parameters, each value parsed once
/// (or decoded from sexagesimal digits) and carried with its unit.
fn load_conversion_record(
    t: &CatalogTables,
    kind: RecordKind,
    code: u32,
    operation: &OperationRecord,
) -> Result<ConversionRecord, LoadFailure> {
    let method = object_id(kind, code, &operation.method)?;
    let mut parameters = Vec::with_capacity(operation.parameters.len());
    for parameter in operation.parameters {
        let ParameterValue::Value { value, unit } = &parameter.value else {
            return Err(load_err(
                kind,
                code,
                "conversion parameter",
                "must carry a plain value",
            )
            .into());
        };
        let (parsed, unit) = value_with_unit(t, kind, code, *value, unit)?;
        let parameter = ConversionParameter::new(parameter.name, parsed, unit).map_err(|_| {
            LoadFailure::from(load_err(
                kind,
                code,
                "conversion parameter",
                "must build a parameter",
            ))
        })?;
        parameters.push(parameter);
    }
    Ok(ConversionRecord::new(method, parameters))
}

// ===========================================================================
// Operations as steps
// ===========================================================================

/// What can go wrong loading an operation as a step: an invalid record,
/// or a record the engine cannot build a step from yet.
pub(crate) enum LoadFailure {
    /// The record breaks a rule.
    Invalid(RecordError),
    /// The record is valid, but no step can be built from it.
    NotBuildable(PipelineConstructionError),
}

impl From<RecordError> for LoadFailure {
    fn from(error: RecordError) -> Self {
        LoadFailure::Invalid(error)
    }
}

/// A named Helmert parameter's value in the method's own unit. A value
/// already stated in that unit passes verbatim (module documentation);
/// any other unit converts through the engine's unit model.
fn helmert_parameter(
    t: &CatalogTables,
    code: u32,
    operation: &OperationRecord,
    name: &'static str,
    target: HelmertUnit,
) -> Result<f64, LoadFailure> {
    let kind = RecordKind::Operation;
    let parameter = operation
        .parameters
        .iter()
        .find(|parameter| parameter.name == name)
        .ok_or(LoadFailure::NotBuildable(
            PipelineConstructionError::MissingParameter { parameter: name },
        ))?;
    let ParameterValue::Value { value, unit } = &parameter.value else {
        return Err(load_err(kind, code, "parameter", "must carry a plain value").into());
    };
    let unit_record = unit_record(t, kind, code, unit)?;
    if unit_record.id == target.verbatim_unit() {
        return Ok(decimal(kind, code, *value)?);
    }
    if let UnitFactor::Sexagesimal(packing) = unit_record.factor {
        // A sexagesimal angular value decodes to degrees, then one
        // multiplication to arc seconds (3600 per degree, exact as a
        // constant; the product rounds once).
        if !matches!(target, HelmertUnit::ArcSeconds) {
            return Err(load_err(
                kind,
                code,
                "parameter unit",
                "must fit the parameter's kind",
            )
            .into());
        }
        let degrees = decode_sexagesimal(value.digits, packing).map_err(|_| {
            load_err(
                kind,
                code,
                "sexagesimal value",
                "must be a well-formed packed sexagesimal value",
            )
        })?;
        return Ok(degrees * 3600.0);
    }
    let parsed = decimal(kind, code, *value)?;
    let factor = unit_factor(kind, code, unit_record)?;
    let expected_kind = target.unit_kind();
    if unit_record.kind != expected_kind {
        return Err(load_err(
            kind,
            code,
            "parameter unit",
            "must fit the parameter's kind",
        )
        .into());
    }
    Ok(target.target_from_base(parsed * factor))
}

/// The three units the Helmert methods state their parameters in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HelmertUnit {
    Meters,
    ArcSeconds,
    PartsPerMillion,
}

impl HelmertUnit {
    /// The registry unit whose values pass verbatim.
    fn verbatim_unit(self) -> RecordId {
        match self {
            // The registry's "metre", arc-second, and parts-per-million
            // unit codes, verified against the EPSG unit table renderings.
            HelmertUnit::Meters => RecordId::new("EPSG", 9001),
            HelmertUnit::ArcSeconds => RecordId::new("EPSG", 9104),
            HelmertUnit::PartsPerMillion => RecordId::new("EPSG", 9202),
        }
    }

    fn unit_kind(self) -> UnitKindRecord {
        match self {
            HelmertUnit::Meters => UnitKindRecord::Linear,
            HelmertUnit::ArcSeconds => UnitKindRecord::Angular,
            HelmertUnit::PartsPerMillion => UnitKindRecord::Scale,
        }
    }

    /// From the kind's base unit (meters, radians, unity) into the
    /// method's unit. The radian and unity conversions each round once
    /// more than a verbatim value, which is why a value already in the
    /// method's unit never takes this path.
    fn target_from_base(self, base: f64) -> f64 {
        match self {
            HelmertUnit::Meters => base,
            HelmertUnit::ArcSeconds => base * (648_000.0 / core::f64::consts::PI),
            HelmertUnit::PartsPerMillion => base * 1.0e6,
        }
    }
}

/// The Helmert-family method the record names, by registry identity:
/// geocentric translations (EPSG:1031), Position Vector (EPSG:1033), and
/// Coordinate Frame rotation (EPSG:1032), all in the geocentric domain.
fn helmert_method(
    t: &CatalogTables,
    code: u32,
    operation: &OperationRecord,
) -> Result<Option<Method>, LoadFailure> {
    let epsg = operation.method.authority == "EPSG";
    if !epsg {
        return Ok(None);
    }
    let translations = |t: &CatalogTables| -> Result<[f64; 3], LoadFailure> {
        Ok([
            helmert_parameter(
                t,
                code,
                operation,
                "X-axis translation",
                HelmertUnit::Meters,
            )?,
            helmert_parameter(
                t,
                code,
                operation,
                "Y-axis translation",
                HelmertUnit::Meters,
            )?,
            helmert_parameter(
                t,
                code,
                operation,
                "Z-axis translation",
                HelmertUnit::Meters,
            )?,
        ])
    };
    match operation.method.code {
        1031 => Ok(Some(Method::GeocentricTranslations(
            GeocentricTranslationsParams::new(translations(t)?),
        ))),
        1032 | 1033 => {
            let params = HelmertSevenParams::new(
                translations(t)?,
                [
                    helmert_parameter(
                        t,
                        code,
                        operation,
                        "X-axis rotation",
                        HelmertUnit::ArcSeconds,
                    )?,
                    helmert_parameter(
                        t,
                        code,
                        operation,
                        "Y-axis rotation",
                        HelmertUnit::ArcSeconds,
                    )?,
                    helmert_parameter(
                        t,
                        code,
                        operation,
                        "Z-axis rotation",
                        HelmertUnit::ArcSeconds,
                    )?,
                ],
                helmert_parameter(
                    t,
                    code,
                    operation,
                    "Scale difference",
                    HelmertUnit::PartsPerMillion,
                )?,
            );
            Ok(Some(if operation.method.code == 1033 {
                Method::PositionVectorTransformation(params)
            } else {
                Method::CoordinateFrameRotation(params)
            }))
        }
        _ => Ok(None),
    }
}

/// Loads a transformation record as a usable step, or refuses with its
/// reason: an unimplemented method carries its identity (and, for grids,
/// the record keeps the grid file names) and refuses
/// `MethodNotImplemented` (D69); a record with no stated accuracy
/// refuses `AccuracyUnstatable` (D31).
pub(crate) fn load_operation(
    t: &'static CatalogTables,
    r: &OperationRecord,
) -> Result<Step, LoadFailure> {
    let kind = RecordKind::Operation;
    let code = r.id.code;
    if !matches!(r.kind, OperationKindRecord::Transformation) {
        return Err(LoadFailure::NotBuildable(
            PipelineConstructionError::InvalidParameter {
                field: "transformation lookup",
                reason: "this record is a conversion; it defines a projected CRS",
            },
        ));
    }
    let id = object_id(kind, code, &r.id)?;
    let Some(method) = helmert_method(t, code, r)? else {
        return Err(LoadFailure::NotBuildable(
            PipelineConstructionError::MethodNotImplemented {
                method: object_id(kind, code, &r.method)?,
            },
        ));
    };
    let Some(accuracy) = r.accuracy_m else {
        return Err(LoadFailure::NotBuildable(
            PipelineConstructionError::AccuracyUnstatable {
                method: r.method_name,
            },
        ));
    };
    let accuracy_m = decimal(kind, code, accuracy)?;
    let source_frame = frame_of_crs(t, kind, code, r.source_crs.as_ref())?;
    let target_frame = frame_of_crs(t, kind, code, r.target_crs.as_ref())?;
    let extent = load_extent(kind, code, r.usages)?;
    let step = Step::transformation_with_source(
        method,
        source_frame,
        target_frame,
        accuracy_m,
        crate::accuracy::AccuracySource::Catalog(id.clone()),
        extent,
    )
    .map_err(LoadFailure::NotBuildable)?;
    Ok(step.with_record_context(
        entry_status(&r.status),
        Some(id),
        Some(r.name),
        r.method_reversible,
        Some(&t.identity),
    ))
}

/// The datum identity at one end of a transformation record.
fn frame_of_crs(
    t: &CatalogTables,
    kind: RecordKind,
    code: u32,
    id: Option<&RecordId>,
) -> Result<ObjectId, LoadFailure> {
    let id = id.ok_or_else(|| {
        load_err(
            kind,
            code,
            "CRS pair",
            "a transformation needs its CRS pair",
        )
    })?;
    let record = t
        .crss
        .iter()
        .find(|crs| crs.id == *id)
        .ok_or_else(|| load_err(kind, code, "CRS pair", "must exist in the CRS table"))?;
    let datum = datum_of_crs(t, kind, code, record)?;
    Ok(object_id(kind, code, datum)?)
}

// ===========================================================================
// Entries
// ===========================================================================

/// The `LookupError` of a load failure, with the record's status.
fn lookup_error(status: Status, failure: LoadFailure) -> LookupError {
    match failure {
        LoadFailure::Invalid(error) => LookupError::InvalidRecord(error),
        LoadFailure::NotBuildable(error) => LookupError::NotBuildable { status, error },
    }
}

pub(crate) fn load_unit_entry(
    t: &'static CatalogTables,
    r: &UnitRecord,
) -> Result<Entry<Unit>, LookupError> {
    let status = entry_status(&r.status);
    if let UnitFactor::Sexagesimal(_) = r.factor {
        // A sexagesimal pseudo-unit has no engine unit value; its values
        // decode through the public decoder instead.
        return Err(LookupError::NotBuildable {
            status,
            error: PipelineConstructionError::InvalidParameter {
                field: "unit lookup",
                reason: "a sexagesimal pseudo-unit has no factor; decode values through \
                         decode_sexagesimal",
            },
        });
    }
    let unit = load_unit(t, r).map_err(LookupError::InvalidRecord)?;
    Ok(Entry::new(unit, status, r.name, &t.identity, &[]))
}

pub(crate) fn load_ellipsoid_entry(
    t: &'static CatalogTables,
    r: &EllipsoidRecord,
) -> Result<Entry<Ellipsoid>, LookupError> {
    let ellipsoid = load_ellipsoid(t, r).map_err(LookupError::InvalidRecord)?;
    Ok(Entry::new(
        ellipsoid,
        entry_status(&r.status),
        r.name,
        &t.identity,
        &[],
    ))
}

pub(crate) fn load_prime_meridian_entry(
    t: &'static CatalogTables,
    r: &PrimeMeridianRecord,
) -> Result<Entry<PrimeMeridian>, LookupError> {
    let prime_meridian = load_prime_meridian(t, r).map_err(|failure| match failure {
        LoadFailure::Invalid(error) => LookupError::InvalidRecord(error),
        LoadFailure::NotBuildable(error) => LookupError::NotBuildable {
            status: entry_status(&r.status),
            error,
        },
    })?;
    Ok(Entry::new(
        prime_meridian,
        entry_status(&r.status),
        r.name,
        &t.identity,
        &[],
    ))
}

pub(crate) fn load_datum_entry(
    t: &'static CatalogTables,
    r: &DatumRecord,
) -> Result<Entry<GeodeticDatum>, LookupError> {
    let datum = load_datum(t, r).map_err(|failure| match failure {
        LoadFailure::Invalid(error) => LookupError::InvalidRecord(error),
        LoadFailure::NotBuildable(error) => LookupError::NotBuildable {
            status: entry_status(&r.status),
            error,
        },
    })?;
    Ok(Entry::new(
        datum,
        entry_status(&r.status),
        r.name,
        &t.identity,
        &[],
    ))
}

pub(crate) fn load_crs_entry(
    t: &'static CatalogTables,
    r: &CrsRecord,
) -> Result<Entry<Crs>, LookupError> {
    let crs = load_crs(t, r).map_err(|failure| match failure {
        LoadFailure::Invalid(error) => LookupError::InvalidRecord(error),
        LoadFailure::NotBuildable(error) => LookupError::NotBuildable {
            status: entry_status(&r.status),
            error,
        },
    })?;
    Ok(Entry::new(
        crs,
        entry_status(&r.status),
        r.name,
        &t.identity,
        r.axes,
    ))
}

pub(crate) fn load_operation_entry(
    t: &'static CatalogTables,
    r: &OperationRecord,
) -> Result<Entry<Step>, LookupError> {
    let status = entry_status(&r.status);
    let step = load_operation(t, r).map_err(|failure| lookup_error(status, failure))?;
    Ok(Entry::new(step, status, r.name, &t.identity, &[]))
}
