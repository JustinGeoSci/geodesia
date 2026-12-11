// tests/catalog/validators.rs

//! Validators: every rule accepted once and refused once, with the
//! refusal's kind, code, field, and rule asserted, and the error's
//! rendering checked against its fields.

// Each rule's invalid fixture sits beside the assertion that uses it, so
// a reader checks a rule in one place; several fixtures need `static`
// promotion for the records' `'static` slices.
#![allow(clippy::items_after_statements)]

use geodesia::catalog::record::{
    AxisRecord, CatalogTables, CrsKindRecord, CrsRecord, DatumRecord, DecimalValue,
    EllipsoidRecord, EllipsoidShape, EnsembleRecord, ExtentRecord, OperationKindRecord,
    OperationRecord, ParameterRecord, ParameterValue, PrimeMeridianRecord, RecordId, RecordStatus,
    UnitFactor, UnitKindRecord, UnitRecord, UsageRecord,
};
use geodesia::catalog::validate::{
    RecordError, RecordKind, validate_crs_record, validate_datum_record, validate_ellipsoid_record,
    validate_operation_record, validate_prime_meridian_record, validate_tables,
    validate_unit_record,
};
use geodesia::catalog::{CatalogIdentity, Completeness};

use crate::world::{dec, epsg, test_id};

/// Asserts a refusal names exactly the expected record, field, and rule.
fn refused(result: Result<(), RecordError>, kind: RecordKind, code: u32, field: &str, rule: &str) {
    let Err(error) = result else {
        panic!("the rule must refuse: {field} {rule}");
    };
    assert_eq!(error.kind(), kind, "{field}: kind");
    assert_eq!(error.code(), code, "{field}: code");
    assert_eq!(error.field(), field, "field");
    assert_eq!(error.rule(), rule, "{field}: rule");
}

fn accepted(result: Result<(), RecordError>, what: &str) {
    if let Err(error) = result {
        panic!("{what} must validate: {error}");
    }
}

// A valid baseline per record kind, mutated one field at a time below.

fn unit() -> UnitRecord {
    UnitRecord::new(
        test_id(1),
        "test unit",
        UnitKindRecord::Linear,
        UnitFactor::Ratio {
            numerator: dec("1"),
            denominator: dec("1"),
        },
    )
}

fn ellipsoid() -> EllipsoidRecord {
    EllipsoidRecord::new(
        test_id(2),
        "test ellipsoid",
        dec("6378137"),
        epsg(9001),
        EllipsoidShape::InverseFlattening(dec("298.26")),
    )
}

fn meridian() -> PrimeMeridianRecord {
    PrimeMeridianRecord::new(test_id(3), "test meridian", dec("0"), epsg(9102))
}

fn datum() -> DatumRecord {
    DatumRecord::new(test_id(4), "test datum", epsg(7030), epsg(8901))
}

const AXES: [AxisRecord; 2] = [
    AxisRecord::new(
        "Geodetic latitude",
        "Lat",
        "north",
        1,
        RecordId::new("EPSG", 9102),
    ),
    AxisRecord::new(
        "Geodetic longitude",
        "Lon",
        "east",
        2,
        RecordId::new("EPSG", 9102),
    ),
];

fn crs() -> CrsRecord {
    CrsRecord::new(test_id(5), "test CRS", CrsKindRecord::Geographic2D, &AXES)
        .with_datum(epsg(6326))
}

fn operation() -> OperationRecord {
    OperationRecord::new(
        test_id(6),
        "test operation",
        OperationKindRecord::Transformation,
        epsg(1033),
        "Position Vector transformation (geocentric domain)",
        &[],
        true,
    )
    .with_crs_pair(test_id(20), test_id(21))
    .with_accuracy_m(dec("2.0"))
}

fn extent() -> ExtentRecord {
    ExtentRecord::new(
        test_id(7),
        "test extent",
        "",
        dec("-10"),
        dec("40"),
        dec("0"),
        dec("50"),
    )
}

const AUTHORITY_RULE: &str =
    "must carry a valid authority name (a well-known authority in its exact spelling)";
const GRAMMAR_RULE: &str = "must satisfy the decimal grammar";

#[test]
fn validators_error_rendering_is_built_from_its_fields() {
    let bad = ellipsoid().with_status(RecordStatus::Current);
    let mut record = bad;
    record.semi_major = dec("0");
    let Err(error) = validate_ellipsoid_record(&record) else {
        panic!("a zero semi-major axis must refuse");
    };
    assert_eq!(
        error.to_string(),
        "invalid ellipsoid record 2: semi_major must be positive"
    );
    assert_eq!(
        format!(
            "invalid {} record {}: {} {}",
            error.kind(),
            error.code(),
            error.field(),
            error.rule()
        ),
        error.to_string()
    );
}

#[test]
fn validators_unit_rules() {
    let kind = RecordKind::Unit;
    accepted(validate_unit_record(&unit()), "the baseline unit");
    let mut bad = unit();
    bad.id = RecordId::new("epsg", 1);
    refused(validate_unit_record(&bad), kind, 1, "id", AUTHORITY_RULE);
    let mut bad = unit();
    bad.name = "";
    refused(
        validate_unit_record(&bad),
        kind,
        1,
        "name",
        "must not be empty",
    );
    let mut bad = unit();
    bad.factor = UnitFactor::Ratio {
        numerator: dec(".5"),
        denominator: dec("1"),
    };
    refused(
        validate_unit_record(&bad),
        kind,
        1,
        "factor numerator",
        GRAMMAR_RULE,
    );
    let mut bad = unit();
    bad.factor = UnitFactor::Ratio {
        numerator: dec("1"),
        denominator: dec("e5"),
    };
    refused(
        validate_unit_record(&bad),
        kind,
        1,
        "factor denominator",
        GRAMMAR_RULE,
    );
    let mut bad = unit();
    bad.factor = UnitFactor::Ratio {
        numerator: dec("-1"),
        denominator: dec("1"),
    };
    refused(
        validate_unit_record(&bad),
        kind,
        1,
        "factor numerator",
        "must be strictly positive",
    );
    let mut bad = unit();
    bad.factor = UnitFactor::Ratio {
        numerator: dec("1"),
        denominator: dec("0.000e10"),
    };
    refused(
        validate_unit_record(&bad),
        kind,
        1,
        "factor denominator",
        "must be strictly positive",
    );
    let mut bad = unit();
    bad.factor = UnitFactor::Sexagesimal(geodesia::Packing::Dms);
    refused(
        validate_unit_record(&bad),
        kind,
        1,
        "factor",
        "a sexagesimal packing applies to an angular unit only",
    );
    static BAD_SUCCESSOR: [RecordId; 1] = [RecordId::new("", 9)];
    let bad = unit().with_status(RecordStatus::Deprecated {
        successors: &BAD_SUCCESSOR,
        reason: None,
        date: None,
    });
    refused(
        validate_unit_record(&bad),
        kind,
        1,
        "status successor",
        AUTHORITY_RULE,
    );
}

#[test]
fn validators_ellipsoid_rules() {
    let kind = RecordKind::Ellipsoid;
    accepted(
        validate_ellipsoid_record(&ellipsoid()),
        "the baseline ellipsoid",
    );
    let sphere = EllipsoidRecord::new(
        test_id(2),
        "test sphere",
        dec("6378137"),
        epsg(9001),
        EllipsoidShape::Sphere,
    );
    accepted(validate_ellipsoid_record(&sphere), "the sphere shape");
    let mut bad = ellipsoid();
    bad.id = RecordId::new("not a token!", 2);
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "id",
        AUTHORITY_RULE,
    );
    let mut bad = ellipsoid();
    bad.name = "";
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "name",
        "must not be empty",
    );
    let mut bad = ellipsoid();
    bad.unit = RecordId::new("ogc", 9001);
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "unit",
        AUTHORITY_RULE,
    );
    let mut bad = ellipsoid();
    bad.semi_major = dec("6378137 m");
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "semi_major",
        GRAMMAR_RULE,
    );
    let mut bad = ellipsoid();
    bad.semi_major = dec("-6378137");
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "semi_major",
        "must be positive",
    );
    let mut bad = ellipsoid();
    bad.shape = EllipsoidShape::InverseFlattening(dec("+298"));
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "inverse flattening",
        GRAMMAR_RULE,
    );
    let mut bad = ellipsoid();
    bad.shape = EllipsoidShape::InverseFlattening(dec("1.000"));
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "inverse flattening",
        "must exceed one",
    );
}

#[test]
fn validators_ellipsoid_semi_minor_rules() {
    let kind = RecordKind::Ellipsoid;
    let mut bad = ellipsoid();
    bad.shape = EllipsoidShape::SemiMinor(dec("63567.52.3"));
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "semi-minor axis",
        GRAMMAR_RULE,
    );
    let mut bad = ellipsoid();
    bad.shape = EllipsoidShape::SemiMinor(dec("0"));
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "semi-minor axis",
        "must be positive",
    );
    let mut bad = ellipsoid();
    bad.shape = EllipsoidShape::SemiMinor(dec("6378137.5"));
    refused(
        validate_ellipsoid_record(&bad),
        kind,
        2,
        "semi-minor axis",
        "must not exceed the semi-major axis",
    );
    // The comparison is exact on the text, exponent forms included.
    let mut same = ellipsoid();
    same.shape = EllipsoidShape::SemiMinor(dec("63781.37e2"));
    accepted(validate_ellipsoid_record(&same), "an equal semi-minor axis");
}

#[test]
fn validators_prime_meridian_rules() {
    let kind = RecordKind::PrimeMeridian;
    accepted(
        validate_prime_meridian_record(&meridian()),
        "the baseline meridian",
    );
    let mut bad = meridian();
    bad.id = RecordId::new("OGc", 3);
    refused(
        validate_prime_meridian_record(&bad),
        kind,
        3,
        "id",
        AUTHORITY_RULE,
    );
    let mut bad = meridian();
    bad.name = "";
    refused(
        validate_prime_meridian_record(&bad),
        kind,
        3,
        "name",
        "must not be empty",
    );
    let mut bad = meridian();
    bad.unit = RecordId::new("", 9102);
    refused(
        validate_prime_meridian_record(&bad),
        kind,
        3,
        "unit",
        AUTHORITY_RULE,
    );
    let mut bad = meridian();
    bad.greenwich_longitude = dec("2.20.14");
    refused(
        validate_prime_meridian_record(&bad),
        kind,
        3,
        "greenwich_longitude",
        GRAMMAR_RULE,
    );
}

#[test]
fn validators_datum_rules() {
    let kind = RecordKind::Datum;
    accepted(validate_datum_record(&datum()), "the baseline datum");
    let mut bad = datum();
    bad.id = RecordId::new("a b", 4);
    refused(validate_datum_record(&bad), kind, 4, "id", AUTHORITY_RULE);
    let mut bad = datum();
    bad.name = "";
    refused(
        validate_datum_record(&bad),
        kind,
        4,
        "name",
        "must not be empty",
    );
    let mut bad = datum();
    bad.ellipsoid = RecordId::new("", 7030);
    refused(
        validate_datum_record(&bad),
        kind,
        4,
        "ellipsoid",
        AUTHORITY_RULE,
    );
    let mut bad = datum();
    bad.prime_meridian = RecordId::new("", 8901);
    refused(
        validate_datum_record(&bad),
        kind,
        4,
        "prime_meridian",
        AUTHORITY_RULE,
    );
    let bad = datum().with_frame_epoch(dec("epoch"));
    refused(
        validate_datum_record(&bad),
        kind,
        4,
        "frame_epoch",
        GRAMMAR_RULE,
    );
    static MEMBERS: [RecordId; 1] = [RecordId::new("EPSG", 6322)];
    let bad = datum().with_ensemble(EnsembleRecord::new(dec("two"), &MEMBERS));
    refused(
        validate_datum_record(&bad),
        kind,
        4,
        "ensemble accuracy",
        GRAMMAR_RULE,
    );
    let bad = datum().with_ensemble(EnsembleRecord::new(dec("0.0"), &MEMBERS));
    refused(
        validate_datum_record(&bad),
        kind,
        4,
        "ensemble accuracy",
        "must be strictly positive",
    );
    static BAD_MEMBERS: [RecordId; 1] = [RecordId::new("e p s g", 6322)];
    let bad = datum().with_ensemble(EnsembleRecord::new(dec("2.0"), &BAD_MEMBERS));
    refused(
        validate_datum_record(&bad),
        kind,
        4,
        "ensemble member",
        AUTHORITY_RULE,
    );
}

#[test]
fn validators_extent_rules_through_usages() {
    let kind = RecordKind::Datum;
    fn with_extent(extent: ExtentRecord) -> Result<(), RecordError> {
        // The usage slice must be 'static for the record type, so the
        // check runs through a leaked box; the test process owns it.
        let usages: &'static [UsageRecord] =
            Box::leak(Box::new([UsageRecord::new("test scope", extent)]));
        validate_datum_record(&datum().with_usages(usages))
    }
    accepted(with_extent(extent()), "the baseline extent");
    let mut bad = extent();
    bad.id = RecordId::new("x/y", 7);
    refused(with_extent(bad), kind, 4, "extent id", AUTHORITY_RULE);
    let mut bad = extent();
    bad.name = "";
    refused(
        with_extent(bad),
        kind,
        4,
        "extent name",
        "must not be empty",
    );
    let mut bad = extent();
    bad.west_deg = dec("west");
    refused(with_extent(bad), kind, 4, "extent west", GRAMMAR_RULE);
    let mut bad = extent();
    bad.west_deg = dec("-180.5");
    refused(
        with_extent(bad),
        kind,
        4,
        "extent west",
        "must lie within its domain",
    );
    let mut bad = extent();
    bad.east_deg = dec("1.9e2");
    refused(
        with_extent(bad),
        kind,
        4,
        "extent east",
        "must lie within its domain",
    );
    let mut bad = extent();
    bad.south_deg = dec("-90.01");
    refused(
        with_extent(bad),
        kind,
        4,
        "extent south",
        "must lie within its domain",
    );
    let mut bad = extent();
    bad.north_deg = dec("91");
    refused(
        with_extent(bad),
        kind,
        4,
        "extent north",
        "must lie within its domain",
    );
    let mut bad = extent();
    bad.south_deg = dec("50");
    bad.north_deg = dec("40");
    refused(
        with_extent(bad),
        kind,
        4,
        "extent south",
        "must not exceed the extent's north edge",
    );
    // An antimeridian-crossing box (west greater than east) is valid.
    let mut crossing = extent();
    crossing.west_deg = dec("167.65");
    crossing.east_deg = dec("-63.88");
    accepted(with_extent(crossing), "an antimeridian-crossing extent");
}

#[test]
fn validators_crs_rules() {
    let kind = RecordKind::Crs;
    accepted(validate_crs_record(&crs()), "the baseline CRS");
    let mut bad = crs();
    bad.id = RecordId::new("Epsg", 5);
    refused(validate_crs_record(&bad), kind, 5, "id", AUTHORITY_RULE);
    let mut bad = crs();
    bad.name = "";
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "name",
        "must not be empty",
    );
    let mut bad = crs();
    bad.datum = None;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "datum",
        "is required for this kind",
    );
    let bad = crs().with_base(test_id(21), test_id(40));
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "base_crs",
        "applies to projected records only",
    );
    let projected = CrsRecord::new(
        test_id(5),
        "test projected",
        CrsKindRecord::Projected,
        &AXES,
    );
    refused(
        validate_crs_record(&projected),
        kind,
        5,
        "base_crs",
        "a projected record needs its base and conversion",
    );
    let bad = projected
        .with_base(test_id(21), test_id(40))
        .with_datum(epsg(6326));
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "datum",
        "a projected record carries its datum through its base",
    );
}

#[test]
fn validators_crs_axis_rules() {
    let kind = RecordKind::Crs;
    let mut bad = crs();
    bad.kind = CrsKindRecord::Geographic3D;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "axes",
        "must match the kind's axis count",
    );
    static NAMELESS: [AxisRecord; 2] = [
        AxisRecord::new("", "Lat", "north", 1, RecordId::new("EPSG", 9102)),
        AxisRecord::new(
            "Geodetic longitude",
            "Lon",
            "east",
            2,
            RecordId::new("EPSG", 9102),
        ),
    ];
    let mut bad = crs();
    bad.axes = &NAMELESS;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "axis name",
        "must not be empty",
    );
    static UNABBREVIATED: [AxisRecord; 2] = [
        AxisRecord::new(
            "Geodetic latitude",
            "",
            "north",
            1,
            RecordId::new("EPSG", 9102),
        ),
        AxisRecord::new(
            "Geodetic longitude",
            "Lon",
            "east",
            2,
            RecordId::new("EPSG", 9102),
        ),
    ];
    let mut bad = crs();
    bad.axes = &UNABBREVIATED;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "axis abbreviation",
        "must not be empty",
    );
    static DISORIENTED: [AxisRecord; 2] = [
        AxisRecord::new(
            "Geodetic latitude",
            "Lat",
            "North",
            1,
            RecordId::new("EPSG", 9102),
        ),
        AxisRecord::new(
            "Geodetic longitude",
            "Lon",
            "east",
            2,
            RecordId::new("EPSG", 9102),
        ),
    ];
    let mut bad = crs();
    bad.axes = &DISORIENTED;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "axis orientation",
        "must be a recognized text",
    );
}

#[test]
fn validators_crs_axis_order_and_unit_rules() {
    let kind = RecordKind::Crs;
    static MISORDERED: [AxisRecord; 2] = [
        AxisRecord::new(
            "Geodetic latitude",
            "Lat",
            "north",
            2,
            RecordId::new("EPSG", 9102),
        ),
        AxisRecord::new(
            "Geodetic longitude",
            "Lon",
            "east",
            1,
            RecordId::new("EPSG", 9102),
        ),
    ];
    let mut bad = crs();
    bad.axes = &MISORDERED;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "axis order",
        "must run from one upward in sequence",
    );
    static UNITLESS: [AxisRecord; 2] = [
        AxisRecord::new(
            "Geodetic latitude",
            "Lat",
            "north",
            1,
            RecordId::new("", 9102),
        ),
        AxisRecord::new(
            "Geodetic longitude",
            "Lon",
            "east",
            2,
            RecordId::new("EPSG", 9102),
        ),
    ];
    let mut bad = crs();
    bad.axes = &UNITLESS;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "axis unit",
        AUTHORITY_RULE,
    );
    static REPEATED: [AxisRecord; 2] = [
        AxisRecord::new(
            "Geodetic latitude",
            "Lat",
            "north",
            1,
            RecordId::new("EPSG", 9102),
        ),
        AxisRecord::new(
            "Geodetic latitude again",
            "Lat2",
            "north",
            2,
            RecordId::new("EPSG", 9102),
        ),
    ];
    let mut bad = crs();
    bad.axes = &REPEATED;
    refused(
        validate_crs_record(&bad),
        kind,
        5,
        "axis orientation",
        "must not repeat another axis's orientation",
    );
}

#[test]
fn validators_operation_rules() {
    let kind = RecordKind::Operation;
    accepted(
        validate_operation_record(&operation()),
        "the baseline operation",
    );
    let mut bad = operation();
    bad.id = RecordId::new("ogC", 6);
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "id",
        AUTHORITY_RULE,
    );
    let mut bad = operation();
    bad.name = "";
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "name",
        "must not be empty",
    );
    let mut bad = operation();
    bad.method = RecordId::new("", 1033);
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "method",
        AUTHORITY_RULE,
    );
    let mut bad = operation();
    bad.method_name = "";
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "method_name",
        "must not be empty",
    );
    let mut bad = operation();
    bad.source_crs = None;
    bad.target_crs = None;
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "source_crs",
        "a transformation needs its CRS pair",
    );
    let mut bad = operation();
    bad.kind = OperationKindRecord::Conversion;
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "source_crs",
        "a conversion carries no CRS pair",
    );
    let bad = {
        let mut record = operation();
        record.accuracy_m = Some(dec("two meters"));
        record
    };
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "accuracy_m",
        GRAMMAR_RULE,
    );
    let bad = {
        let mut record = operation();
        record.accuracy_m = Some(dec("-2.0"));
        record
    };
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "accuracy_m",
        "must not be negative",
    );
    let good = {
        let mut record = operation();
        record.accuracy_m = Some(dec("0."));
        record
    };
    accepted(
        validate_operation_record(&good),
        "a zero accuracy, the registry's statement of an exact operation",
    );
}

#[test]
fn validators_operation_parameter_rules() {
    let kind = RecordKind::Operation;
    static NAMELESS: [ParameterRecord; 1] = [ParameterRecord::new(
        RecordId::new("TEST", 70),
        "",
        ParameterValue::File("test.gsb"),
    )];
    let mut bad = operation();
    bad.parameters = &NAMELESS;
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "parameter name",
        "must not be empty",
    );
    static UNGRAMMATICAL: [ParameterRecord; 1] = [ParameterRecord::new(
        RecordId::new("TEST", 70),
        "X-axis translation",
        ParameterValue::Value {
            value: DecimalValue::new("4,5"),
            unit: RecordId::new("EPSG", 9001),
        },
    )];
    let mut bad = operation();
    bad.parameters = &UNGRAMMATICAL;
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "parameter value",
        GRAMMAR_RULE,
    );
    static UNITLESS: [ParameterRecord; 1] = [ParameterRecord::new(
        RecordId::new("TEST", 70),
        "X-axis translation",
        ParameterValue::Value {
            value: DecimalValue::new("4.5"),
            unit: RecordId::new("", 9001),
        },
    )];
    let mut bad = operation();
    bad.parameters = &UNITLESS;
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "parameter unit",
        AUTHORITY_RULE,
    );
    static FILELESS: [ParameterRecord; 1] = [ParameterRecord::new(
        RecordId::new("TEST", 70),
        "Latitude and longitude difference file",
        ParameterValue::File(""),
    )];
    let mut bad = operation();
    bad.parameters = &FILELESS;
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "parameter file",
        "must not be empty",
    );
    static NAMELESS_REFERENCE: [ParameterRecord; 1] = [ParameterRecord::new(
        RecordId::new("TEST", 70),
        "EPSG code for Interpolation CRS",
        ParameterValue::Reference(RecordId::new("", 4326)),
    )];
    let mut bad = operation();
    bad.parameters = &NAMELESS_REFERENCE;
    refused(
        validate_operation_record(&bad),
        kind,
        6,
        "parameter reference",
        AUTHORITY_RULE,
    );
    static REFERENCE: [ParameterRecord; 1] = [ParameterRecord::new(
        RecordId::new("TEST", 70),
        "EPSG code for Interpolation CRS",
        ParameterValue::Reference(RecordId::new("EPSG", 4326)),
    )];
    let mut good = operation();
    good.parameters = &REFERENCE;
    accepted(
        validate_operation_record(&good),
        "a parameter stated as another entity's code",
    );
}

#[test]
fn validators_decimal_grammar_accepts_the_registry_trailing_dot() {
    // The registry prints some whole-number accuracies as "1."; the
    // grammar admits the print, and the exact ordering treats it as the
    // whole number it spells, which the extent rules demonstrate: a
    // south edge of "50." equals "50", so it does not exceed the north
    // edge, while "50.1" does.
    let mut good = operation();
    good.accuracy_m = Some(DecimalValue::new("1."));
    accepted(validate_operation_record(&good), "a trailing-dot accuracy");
    let equal_edges = ExtentRecord::new(
        test_id(7),
        "test extent",
        "",
        dec("-10"),
        dec("50."),
        dec("0"),
        dec("50"),
    );
    // The usage slice must be 'static for the record type, so the
    // checks run through leaked boxes; the test process owns them.
    let usages: &'static [UsageRecord] =
        Box::leak(Box::new([UsageRecord::new("test scope", equal_edges)]));
    let mut good = operation();
    good.usages = usages;
    accepted(
        validate_operation_record(&good),
        "a trailing-dot edge equal to its whole number",
    );
    let above = ExtentRecord::new(
        test_id(7),
        "test extent",
        "",
        dec("-10"),
        dec("50.1"),
        dec("0"),
        dec("50."),
    );
    let usages: &'static [UsageRecord] =
        Box::leak(Box::new([UsageRecord::new("test scope", above)]));
    let mut bad = operation();
    bad.usages = usages;
    refused(
        validate_operation_record(&bad),
        RecordKind::Operation,
        6,
        "extent south",
        "must not exceed the extent's north edge",
    );
}

// ===========================================================================
// Whole-table rules
// ===========================================================================

fn identity() -> CatalogIdentity {
    CatalogIdentity::new(
        "Test Dataset",
        "1.0",
        "geodesia-tests",
        "0.0.0",
        Completeness::Complete,
    )
}

#[test]
fn validators_tables_accept_the_shared_world() {
    accepted(validate_tables(&crate::world::TABLES), "the shared world");
}

/// The meter and degree unit records the table tests reuse.
const METER_RECORD: UnitRecord = UnitRecord::new(
    RecordId::new("EPSG", 9001),
    "metre",
    UnitKindRecord::Linear,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("1"),
        denominator: DecimalValue::new("1"),
    },
);

const DEGREE_RECORD: UnitRecord = UnitRecord::new(
    RecordId::new("EPSG", 9102),
    "degree",
    UnitKindRecord::Angular,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("0.0174532925199433"),
        denominator: DecimalValue::new("1"),
    },
);

const TEST_UNIT_RECORD: UnitRecord = UnitRecord::new(
    RecordId::new("TEST", 1),
    "test unit",
    UnitKindRecord::Linear,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("1"),
        denominator: DecimalValue::new("1"),
    },
);

#[test]
fn validators_tables_refuse_misordered_and_duplicate_keys() {
    let kind = RecordKind::Tables;
    static MISORDERED: [UnitRecord; 2] = [DEGREE_RECORD, METER_RECORD];
    let tables = CatalogTables::new(identity(), &MISORDERED, &[], &[], &[], &[], &[]);
    refused(
        validate_tables(&tables),
        kind,
        9001,
        "units",
        "must be strictly sorted",
    );
    static DUPLICATED: [UnitRecord; 2] = [METER_RECORD, METER_RECORD];
    let tables = CatalogTables::new(identity(), &DUPLICATED, &[], &[], &[], &[], &[]);
    refused(
        validate_tables(&tables),
        kind,
        9001,
        "units",
        "must be strictly sorted",
    );
    // Authority names order by bytes before codes, so TEST follows EPSG.
    static CROSS_AUTHORITY: [UnitRecord; 2] = [TEST_UNIT_RECORD, METER_RECORD];
    let tables = CatalogTables::new(identity(), &CROSS_AUTHORITY, &[], &[], &[], &[], &[]);
    refused(
        validate_tables(&tables),
        kind,
        9001,
        "units",
        "must be strictly sorted",
    );
}

#[test]
fn validators_tables_refuse_dangling_references() {
    let kind = RecordKind::Tables;
    // An ellipsoid whose unit is nowhere.
    static LONE_ELLIPSOID: [EllipsoidRecord; 1] = [EllipsoidRecord::new(
        RecordId::new("EPSG", 7030),
        "WGS 84",
        DecimalValue::new("6378137"),
        RecordId::new("EPSG", 9001),
        EllipsoidShape::Sphere,
    )];
    let tables = CatalogTables::new(identity(), &[], &LONE_ELLIPSOID, &[], &[], &[], &[]);
    refused(
        validate_tables(&tables),
        kind,
        7030,
        "ellipsoid unit",
        "must exist",
    );
    // A prime meridian whose unit is nowhere.
    static LONE_MERIDIAN: [PrimeMeridianRecord; 1] = [PrimeMeridianRecord::new(
        RecordId::new("EPSG", 8901),
        "Greenwich",
        DecimalValue::new("0"),
        RecordId::new("EPSG", 9102),
    )];
    let tables = CatalogTables::new(identity(), &[], &[], &LONE_MERIDIAN, &[], &[], &[]);
    refused(
        validate_tables(&tables),
        kind,
        8901,
        "prime meridian unit",
        "must exist",
    );
    // A datum whose parts are nowhere.
    static LONE_DATUM: [DatumRecord; 1] = [DatumRecord::new(
        RecordId::new("EPSG", 6326),
        "World Geodetic System 1984 ensemble",
        RecordId::new("EPSG", 7030),
        RecordId::new("EPSG", 8901),
    )];
    let tables = CatalogTables::new(identity(), &[], &[], &[], &LONE_DATUM, &[], &[]);
    refused(
        validate_tables(&tables),
        kind,
        6326,
        "datum ellipsoid",
        "must exist",
    );
    // A CRS whose datum is nowhere.
    static LONE_CRS: [CrsRecord; 1] = [CrsRecord::new(
        RecordId::new("TEST", 20),
        "test CRS",
        CrsKindRecord::Geographic2D,
        &AXES,
    )
    .with_datum(RecordId::new("EPSG", 6326))];
    static CRS_UNITS: [UnitRecord; 1] = [UnitRecord::new(
        RecordId::new("EPSG", 9102),
        "degree",
        UnitKindRecord::Angular,
        UnitFactor::Ratio {
            numerator: DecimalValue::new("0.0174532925199433"),
            denominator: DecimalValue::new("1"),
        },
    )];
    let tables = CatalogTables::new(identity(), &CRS_UNITS, &[], &[], &[], &LONE_CRS, &[]);
    refused(
        validate_tables(&tables),
        kind,
        20,
        "CRS datum",
        "must exist",
    );
    // An operation whose endpoints are nowhere.
    static LONE_OPERATION: [OperationRecord; 1] = [OperationRecord::new(
        RecordId::new("EPSG", 1238),
        "WGS 72 to WGS 84",
        OperationKindRecord::Transformation,
        RecordId::new("EPSG", 1033),
        "Position Vector transformation (geocentric domain)",
        &[],
        true,
    )
    .with_crs_pair(RecordId::new("TEST", 20), RecordId::new("TEST", 21))
    .with_accuracy_m(DecimalValue::new("2.0"))];
    let tables = CatalogTables::new(identity(), &[], &[], &[], &[], &[], &LONE_OPERATION);
    refused(
        validate_tables(&tables),
        kind,
        1238,
        "source CRS",
        "must exist",
    );
}

// Shared fixtures for the cross-record table tests below.
static GC_AXES: [AxisRecord; 3] = [
    AxisRecord::new(
        "Geocentric X",
        "X",
        "geocentricX",
        1,
        RecordId::new("EPSG", 9001),
    ),
    AxisRecord::new(
        "Geocentric Y",
        "Y",
        "geocentricY",
        2,
        RecordId::new("EPSG", 9001),
    ),
    AxisRecord::new(
        "Geocentric Z",
        "Z",
        "geocentricZ",
        3,
        RecordId::new("EPSG", 9001),
    ),
];
static EN_AXES: [AxisRecord; 2] = [
    AxisRecord::new("Easting", "E", "east", 1, RecordId::new("EPSG", 9001)),
    AxisRecord::new("Northing", "N", "north", 2, RecordId::new("EPSG", 9001)),
];
static FIXTURE_UNITS: [UnitRecord; 2] = [METER_RECORD, DEGREE_RECORD];
static SPHERE: [EllipsoidRecord; 1] = [EllipsoidRecord::new(
    RecordId::new("TEST", 5),
    "test sphere",
    DecimalValue::new("6378137"),
    RecordId::new("EPSG", 9001),
    EllipsoidShape::Sphere,
)];
static MERIDIAN: [PrimeMeridianRecord; 1] = [PrimeMeridianRecord::new(
    RecordId::new("TEST", 6),
    "test meridian",
    DecimalValue::new("0"),
    RecordId::new("EPSG", 9001),
)];
static DATUMS: [DatumRecord; 1] = [DatumRecord::new(
    RecordId::new("TEST", 10),
    "test datum",
    RecordId::new("TEST", 5),
    RecordId::new("TEST", 6),
)];
#[test]
fn validators_tables_refuse_a_non_geographic_base() {
    let kind = RecordKind::Tables;
    static CONVERSION: [OperationRecord; 1] = [OperationRecord::new(
        RecordId::new("TEST", 40),
        "test conversion",
        OperationKindRecord::Conversion,
        RecordId::new("EPSG", 1024),
        "Popular Visualisation Pseudo Mercator",
        &[],
        true,
    )];
    static CRSS: [CrsRecord; 2] = [
        CrsRecord::new(
            RecordId::new("TEST", 20),
            "test geocentric",
            CrsKindRecord::Geocentric,
            &GC_AXES,
        )
        .with_datum(RecordId::new("TEST", 10)),
        CrsRecord::new(
            RecordId::new("TEST", 23),
            "test projected",
            CrsKindRecord::Projected,
            &EN_AXES,
        )
        .with_base(RecordId::new("TEST", 20), RecordId::new("TEST", 40)),
    ];
    let tables = CatalogTables::new(
        identity(),
        &FIXTURE_UNITS,
        &SPHERE,
        &MERIDIAN,
        &DATUMS,
        &CRSS,
        &CONVERSION,
    );
    refused(
        validate_tables(&tables),
        kind,
        23,
        "base CRS",
        "must be geographic",
    );
}

#[test]
fn validators_tables_refuse_a_conversion_that_is_a_transformation() {
    let kind = RecordKind::Tables;
    static TRANSFORMATION: [OperationRecord; 1] = [OperationRecord::new(
        RecordId::new("TEST", 40),
        "test transformation",
        OperationKindRecord::Transformation,
        RecordId::new("EPSG", 1033),
        "Position Vector transformation (geocentric domain)",
        &[],
        true,
    )
    .with_crs_pair(RecordId::new("TEST", 20), RecordId::new("TEST", 20))
    .with_accuracy_m(DecimalValue::new("2.0"))];
    static GEO_AXES: [AxisRecord; 2] = [
        AxisRecord::new(
            "Geodetic latitude",
            "Lat",
            "north",
            1,
            RecordId::new("EPSG", 9102),
        ),
        AxisRecord::new(
            "Geodetic longitude",
            "Lon",
            "east",
            2,
            RecordId::new("EPSG", 9102),
        ),
    ];
    static CRSS_GEO: [CrsRecord; 2] = [
        CrsRecord::new(
            RecordId::new("TEST", 20),
            "test geographic",
            CrsKindRecord::Geographic2D,
            &GEO_AXES,
        )
        .with_datum(RecordId::new("TEST", 10)),
        CrsRecord::new(
            RecordId::new("TEST", 23),
            "test projected",
            CrsKindRecord::Projected,
            &EN_AXES,
        )
        .with_base(RecordId::new("TEST", 20), RecordId::new("TEST", 40)),
    ];
    let tables = CatalogTables::new(
        identity(),
        &FIXTURE_UNITS,
        &SPHERE,
        &MERIDIAN,
        &DATUMS,
        &CRSS_GEO,
        &TRANSFORMATION,
    );
    refused(
        validate_tables(&tables),
        kind,
        23,
        "conversion",
        "must be a conversion",
    );
}

#[test]
fn validators_tables_refuse_a_dangling_ensemble_member() {
    let kind = RecordKind::Tables;
    static METER_ONLY: [UnitRecord; 1] = [METER_RECORD];
    static SPHERE: [EllipsoidRecord; 1] = [EllipsoidRecord::new(
        RecordId::new("TEST", 5),
        "test sphere",
        DecimalValue::new("6378137"),
        RecordId::new("EPSG", 9001),
        EllipsoidShape::Sphere,
    )];
    static MERIDIAN: [PrimeMeridianRecord; 1] = [PrimeMeridianRecord::new(
        RecordId::new("TEST", 6),
        "test meridian",
        DecimalValue::new("0"),
        RecordId::new("EPSG", 9001),
    )];
    static ENSEMBLE_MEMBERS: [RecordId; 1] = [RecordId::new("TEST", 11)];
    static ENSEMBLE_DATUM: [DatumRecord; 1] = [DatumRecord::new(
        RecordId::new("TEST", 10),
        "test ensemble",
        RecordId::new("TEST", 5),
        RecordId::new("TEST", 6),
    )
    .with_ensemble(EnsembleRecord::new(
        DecimalValue::new("2.0"),
        &ENSEMBLE_MEMBERS,
    ))];
    let tables = CatalogTables::new(
        identity(),
        &METER_ONLY,
        &SPHERE,
        &MERIDIAN,
        &ENSEMBLE_DATUM,
        &[],
        &[],
    );
    refused(
        validate_tables(&tables),
        kind,
        10,
        "ensemble member",
        "must exist",
    );
}

#[test]
fn validators_tables_refuse_an_axis_unit_of_the_wrong_kind() {
    let kind = RecordKind::Tables;
    // A geographic record whose compass axes reference the meter.
    static LINEAR_COMPASS: [AxisRecord; 2] = [
        AxisRecord::new(
            "Geodetic latitude",
            "Lat",
            "north",
            1,
            RecordId::new("EPSG", 9001),
        ),
        AxisRecord::new(
            "Geodetic longitude",
            "Lon",
            "east",
            2,
            RecordId::new("EPSG", 9001),
        ),
    ];
    static CRSS: [CrsRecord; 1] = [CrsRecord::new(
        RecordId::new("TEST", 20),
        "test geographic",
        CrsKindRecord::Geographic2D,
        &LINEAR_COMPASS,
    )
    .with_datum(RecordId::new("TEST", 10))];
    let tables = CatalogTables::new(
        identity(),
        &FIXTURE_UNITS,
        &SPHERE,
        &MERIDIAN,
        &DATUMS,
        &CRSS,
        &[],
    );
    refused(
        validate_tables(&tables),
        kind,
        20,
        "axis unit",
        "must fit the axis orientation's kind",
    );
}
