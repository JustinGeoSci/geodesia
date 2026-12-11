// tests/catalog/world.rs

// ===========================================================================
// The shared record world: one static test catalog built through the
// public record constructors. Values are source-traced where they restate
// registry facts (the units, both ellipsoids (WGS 84 and WGS 72), and the
// WGS 72 to WGS 84 transformation mirror the core catalog's entries,
// whose sources sit beside them in the crate); everything else is
// synthetic test data under the TEST authority, and the catalog's own
// identity names it a test dataset.
// ===========================================================================

#![allow(dead_code)]

use geodesia::catalog::record::{
    AxisRecord, CatalogTables, CrsKindRecord, CrsRecord, DatumRecord, DecimalValue,
    EllipsoidRecord, EllipsoidShape, EnsembleRecord, ExtentRecord, OperationKindRecord,
    OperationRecord, ParameterRecord, ParameterValue, PrimeMeridianRecord, RecordId, RecordStatus,
    UnitFactor, UnitKindRecord, UnitRecord, UsageRecord,
};
use geodesia::catalog::{CatalogIdentity, Completeness, RecordCatalog};
use geodesia::unit::Packing;

pub fn dec(digits: &'static str) -> DecimalValue {
    DecimalValue::new(digits)
}

pub const fn epsg(code: u32) -> RecordId {
    RecordId::new("EPSG", code)
}

pub const fn test_id(code: u32) -> RecordId {
    RecordId::new("TEST", code)
}

// ===========================================================================
// Units
// ===========================================================================

/// Meter (EPSG:9001), factor 1 by identity (the core entry's source).
const METER: UnitRecord = UnitRecord::new(
    epsg(9001),
    "metre",
    UnitKindRecord::Linear,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("1"),
        denominator: DecimalValue::new("1"),
    },
);

/// Degree (EPSG:9102). The factor text is the registry's own WKT
/// rendering of pi/180 (the core entry's source trace); the parsed value
/// differs from the engine's exact pi/180 constant in the last bits,
/// which the loader tests acknowledge where it matters.
const DEGREE: UnitRecord = UnitRecord::new(
    epsg(9102),
    "degree",
    UnitKindRecord::Angular,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("0.0174532925199433"),
        denominator: DecimalValue::new("1"),
    },
);

/// Arc-second (EPSG:9104). Helmert rotations stated in this unit pass
/// verbatim, so the loader never reads this factor; the ratio is the
/// definitional pi/648000 with the registry's printed pi, synthetic test
/// data here.
const ARC_SECOND: UnitRecord = UnitRecord::new(
    epsg(9104),
    "arc-second",
    UnitKindRecord::Angular,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("3.14159265358979"),
        denominator: DecimalValue::new("648000"),
    },
);

/// Parts per million (EPSG:9202), definitionally 1e-6 of unity. Scale
/// differences stated in this unit pass verbatim.
const PPM: UnitRecord = UnitRecord::new(
    epsg(9202),
    "parts per million",
    UnitKindRecord::Scale,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("0.000001"),
        denominator: DecimalValue::new("1"),
    },
);

/// A sexagesimal DMS pseudo-unit under the test authority (the registry's
/// EPSG:9110 shape).
const SEXAGESIMAL_DMS: UnitRecord = UnitRecord::new(
    test_id(2),
    "test sexagesimal DMS degree",
    UnitKindRecord::Angular,
    UnitFactor::Sexagesimal(Packing::Dms),
);

/// A deprecated kilometer-like unit, for status reporting on units.
const OLD_KILOMETER: UnitRecord = UnitRecord::new(
    test_id(3),
    "test kilometre",
    UnitKindRecord::Linear,
    UnitFactor::Ratio {
        numerator: DecimalValue::new("1000"),
        denominator: DecimalValue::new("1"),
    },
)
.with_status(RecordStatus::Deprecated {
    successors: &[epsg(9001)],
    reason: Some("test deprecation"),
    date: Some("2020-01-01"),
});

const UNITS: [UnitRecord; 6] = [
    METER,
    DEGREE,
    ARC_SECOND,
    PPM,
    SEXAGESIMAL_DMS,
    OLD_KILOMETER,
];

// ===========================================================================
// Ellipsoids and prime meridians
// ===========================================================================

/// WGS 84 (EPSG:7030), a = 6378137 m, 1/f = 298.257223563 (the core
/// entry's sources).
const WGS84: EllipsoidRecord = EllipsoidRecord::new(
    epsg(7030),
    "WGS 84",
    DecimalValue::new("6378137"),
    epsg(9001),
    EllipsoidShape::InverseFlattening(DecimalValue::new("298.257223563")),
);

/// WGS 72 (EPSG:7043), a = 6378135 m, 1/f = 298.26 (the core entry's
/// sources).
const WGS72_ELLIPSOID: EllipsoidRecord = EllipsoidRecord::new(
    epsg(7043),
    "WGS 72",
    DecimalValue::new("6378135"),
    epsg(9001),
    EllipsoidShape::InverseFlattening(DecimalValue::new("298.26")),
);

/// A synthetic sphere stated by its semi-minor axis, exercising that
/// shape.
const TEST_SPHEROID: EllipsoidRecord = EllipsoidRecord::new(
    test_id(5),
    "test spheroid",
    DecimalValue::new("6378137"),
    epsg(9001),
    EllipsoidShape::SemiMinor(DecimalValue::new("6356752.3")),
);

const ELLIPSOIDS: [EllipsoidRecord; 3] = [WGS84, WGS72_ELLIPSOID, TEST_SPHEROID];

/// Greenwich (EPSG:8901), longitude 0 degrees (the core entry's source).
const GREENWICH: PrimeMeridianRecord =
    PrimeMeridianRecord::new(epsg(8901), "Greenwich", DecimalValue::new("0"), epsg(9102));

/// A synthetic prime meridian whose longitude is stated in the
/// sexagesimal pseudo-unit: 2 degrees 20 minutes 14.025 seconds east,
/// packed as 2.2014025.
const TEST_MERIDIAN: PrimeMeridianRecord = PrimeMeridianRecord::new(
    test_id(6),
    "test meridian",
    DecimalValue::new("2.2014025"),
    test_id(2),
);

const PRIME_MERIDIANS: [PrimeMeridianRecord; 2] = [GREENWICH, TEST_MERIDIAN];

// ===========================================================================
// Datums
// ===========================================================================

/// WGS 72 (EPSG:6322), a dynamic frame with frame epoch 1972.0 (the core
/// entry's sources).
const WGS72_DATUM: DatumRecord = DatumRecord::new(
    epsg(6322),
    "World Geodetic System 1972",
    epsg(7043),
    epsg(8901),
)
.with_frame_epoch(DecimalValue::new("1972.0"));

/// WGS 84 ensemble (EPSG:6326) with its registry-stated 2.0 m accuracy
/// (the core entry's sources). The member list is synthetic test data (a
/// real member list names the G-realizations).
const WGS84_ENSEMBLE: DatumRecord = DatumRecord::new(
    epsg(6326),
    "World Geodetic System 1984 ensemble",
    epsg(7030),
    epsg(8901),
)
.with_ensemble(EnsembleRecord::new(DecimalValue::new("2.0"), &[epsg(6322)]));

/// A deprecated synthetic datum naming its successor.
const OLD_DATUM: DatumRecord =
    DatumRecord::new(test_id(10), "test datum (old)", epsg(7030), epsg(8901)).with_status(
        RecordStatus::Deprecated {
            successors: &[epsg(6326)],
            reason: Some("test supersession"),
            date: None,
        },
    );

/// A datum whose ensemble names no members: valid as a record (the shape
/// exists in the wild), refused loudly by the loader, so it is the test
/// world's reachable invalid-record outcome.
const MEMBERLESS_ENSEMBLE: DatumRecord = DatumRecord::new(
    test_id(11),
    "test ensemble without members",
    epsg(7030),
    epsg(8901),
)
.with_ensemble(EnsembleRecord::new(DecimalValue::new("2.0"), &[]));

const DATUMS: [DatumRecord; 4] = [WGS72_DATUM, WGS84_ENSEMBLE, OLD_DATUM, MEMBERLESS_ENSEMBLE];

// ===========================================================================
// CRSs
// ===========================================================================

const LAT_LON_AXES: [AxisRecord; 2] = [
    AxisRecord::new("Geodetic latitude", "Lat", "north", 1, epsg(9102)),
    AxisRecord::new("Geodetic longitude", "Lon", "east", 2, epsg(9102)),
];

const LON_LAT_AXES: [AxisRecord; 2] = [
    AxisRecord::new("Geodetic longitude", "Lon", "east", 1, epsg(9102)),
    AxisRecord::new("Geodetic latitude", "Lat", "north", 2, epsg(9102)),
];

const GEOCENTRIC_AXES: [AxisRecord; 3] = [
    AxisRecord::new("Geocentric X", "X", "geocentricX", 1, epsg(9001)),
    AxisRecord::new("Geocentric Y", "Y", "geocentricY", 2, epsg(9001)),
    AxisRecord::new("Geocentric Z", "Z", "geocentricZ", 3, epsg(9001)),
];

const EAST_NORTH_AXES: [AxisRecord; 2] = [
    AxisRecord::new("Easting", "E", "east", 1, epsg(9001)),
    AxisRecord::new("Northing", "N", "north", 2, epsg(9001)),
];

/// One synthetic usage.
pub const USAGE_A: UsageRecord = UsageRecord::new(
    "test scope A",
    ExtentRecord::new(
        test_id(60),
        "test extent A",
        "",
        DecimalValue::new("-10"),
        DecimalValue::new("40"),
        DecimalValue::new("0"),
        DecimalValue::new("50"),
    ),
);

/// A second synthetic usage, disjoint from the first.
pub const USAGE_B: UsageRecord = UsageRecord::new(
    "test scope B",
    ExtentRecord::new(
        test_id(61),
        "test extent B",
        "",
        DecimalValue::new("20"),
        DecimalValue::new("-5"),
        DecimalValue::new("30"),
        DecimalValue::new("5"),
    ),
);

const TWO_USAGES: [UsageRecord; 2] = [USAGE_A, USAGE_B];
const ONE_USAGE: [UsageRecord; 1] = [USAGE_A];

/// A geographic CRS on the WGS 72 frame.
const CRS_GEO_72: CrsRecord = CrsRecord::new(
    test_id(20),
    "test geographic (WGS 72 frame)",
    CrsKindRecord::Geographic2D,
    &LAT_LON_AXES,
)
.with_datum(epsg(6322));

/// A geographic CRS on the WGS 84 ensemble.
const CRS_GEO_84: CrsRecord = CrsRecord::new(
    test_id(21),
    "test geographic (WGS 84 ensemble)",
    CrsKindRecord::Geographic2D,
    &LAT_LON_AXES,
)
.with_datum(epsg(6326))
.with_usages(&ONE_USAGE);

/// A deprecated geographic CRS naming its successor.
const CRS_OLD: CrsRecord = CrsRecord::new(
    test_id(22),
    "test geographic (old)",
    CrsKindRecord::Geographic2D,
    &LAT_LON_AXES,
)
.with_datum(epsg(6326))
.with_status(RecordStatus::Deprecated {
    successors: &[test_id(21)],
    reason: Some("test deprecation"),
    date: Some("2021-06-30"),
});

/// A projected CRS with two usages, so its extent is the multi-box kind.
const CRS_PROJECTED: CrsRecord = CrsRecord::new(
    test_id(23),
    "test projected",
    CrsKindRecord::Projected,
    &EAST_NORTH_AXES,
)
.with_base(test_id(21), test_id(40))
.with_usages(&TWO_USAGES);

/// A geocentric CRS on the WGS 72 frame.
const CRS_GEOCENTRIC_72: CrsRecord = CrsRecord::new(
    test_id(24),
    "test geocentric (WGS 72 frame)",
    CrsKindRecord::Geocentric,
    &GEOCENTRIC_AXES,
)
.with_datum(epsg(6322));

/// The same geographic world with longitude first, for swap pipelines.
const CRS_GEO_84_LON_LAT: CrsRecord = CrsRecord::new(
    test_id(25),
    "test geographic (longitude first)",
    CrsKindRecord::Geographic2D,
    &LON_LAT_AXES,
)
.with_datum(epsg(6326));

/// A geocentric CRS on the WGS 84 ensemble.
const CRS_GEOCENTRIC_84: CrsRecord = CrsRecord::new(
    test_id(26),
    "test geocentric (WGS 84 ensemble)",
    CrsKindRecord::Geocentric,
    &GEOCENTRIC_AXES,
)
.with_datum(epsg(6326));

const CRSS: [CrsRecord; 7] = [
    CRS_GEO_72,
    CRS_GEO_84,
    CRS_OLD,
    CRS_PROJECTED,
    CRS_GEOCENTRIC_72,
    CRS_GEO_84_LON_LAT,
    CRS_GEOCENTRIC_84,
];

// ===========================================================================
// Operations
// ===========================================================================

/// The WGS 72 to WGS 84 parameters, mirroring the core catalog's
/// source-traced EPSG:1238 entry: translations (0, 0, 4.5) m, rotations
/// (0, 0, 0.554) arc-seconds, scale difference 0.219 ppm, accuracy 2.0 m.
const HELMERT_PARAMETERS: [ParameterRecord; 7] = [
    ParameterRecord::new(
        test_id(70),
        "X-axis translation",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9001),
        },
    )
    .with_sign_reversal(true),
    ParameterRecord::new(
        test_id(71),
        "Y-axis translation",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9001),
        },
    )
    .with_sign_reversal(true),
    ParameterRecord::new(
        test_id(72),
        "Z-axis translation",
        ParameterValue::Value {
            value: DecimalValue::new("4.5"),
            unit: epsg(9001),
        },
    )
    .with_sign_reversal(true),
    ParameterRecord::new(
        test_id(73),
        "X-axis rotation",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9104),
        },
    )
    .with_sign_reversal(true),
    ParameterRecord::new(
        test_id(74),
        "Y-axis rotation",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9104),
        },
    )
    .with_sign_reversal(true),
    ParameterRecord::new(
        test_id(75),
        "Z-axis rotation",
        ParameterValue::Value {
            value: DecimalValue::new("0.554"),
            unit: epsg(9104),
        },
    )
    .with_sign_reversal(true),
    ParameterRecord::new(
        test_id(76),
        "Scale difference",
        ParameterValue::Value {
            value: DecimalValue::new("0.219"),
            unit: epsg(9202),
        },
    )
    .with_sign_reversal(true),
];

/// The transformation mirror of EPSG:1238, usable as a step.
const WGS72_TO_WGS84: OperationRecord = OperationRecord::new(
    epsg(1238),
    "WGS 72 to WGS 84",
    OperationKindRecord::Transformation,
    epsg(1033),
    "Position Vector transformation (geocentric domain)",
    &HELMERT_PARAMETERS,
    true,
)
.with_crs_pair(test_id(20), test_id(21))
.with_accuracy_m(DecimalValue::new("2.0"))
.with_version("test")
.with_variant(1);

/// The Popular Visualisation Pseudo Mercator defining conversion,
/// mirroring the core catalog's source-traced conversion of EPSG:3857
/// (all four parameters zero).
const PSEUDO_MERCATOR_PARAMETERS: [ParameterRecord; 4] = [
    ParameterRecord::new(
        test_id(80),
        "Latitude of natural origin",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9102),
        },
    ),
    ParameterRecord::new(
        test_id(81),
        "Longitude of natural origin",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9102),
        },
    ),
    ParameterRecord::new(
        test_id(82),
        "False easting",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9001),
        },
    ),
    ParameterRecord::new(
        test_id(83),
        "False northing",
        ParameterValue::Value {
            value: DecimalValue::new("0"),
            unit: epsg(9001),
        },
    ),
];

const PROJECTION_CONVERSION: OperationRecord = OperationRecord::new(
    test_id(40),
    "test Pseudo Mercator conversion",
    OperationKindRecord::Conversion,
    epsg(1024),
    "Popular Visualisation Pseudo Mercator",
    &PSEUDO_MERCATOR_PARAMETERS,
    true,
);

/// A transformation whose method the engine does not implement, carrying
/// its grid file name verbatim.
const GRID_PARAMETERS: [ParameterRecord; 1] = [ParameterRecord::new(
    test_id(84),
    "Latitude and longitude difference file",
    ParameterValue::File("test.gsb"),
)];

const GRID_TRANSFORMATION: OperationRecord = OperationRecord::new(
    test_id(41),
    "test grid transformation",
    OperationKindRecord::Transformation,
    test_id(99),
    "test grid method",
    &GRID_PARAMETERS,
    false,
)
.with_crs_pair(test_id(20), test_id(21))
.with_accuracy_m(DecimalValue::new("1.0"));

/// A Helmert transformation the registry states no accuracy for.
const UNSTATED_ACCURACY: OperationRecord = OperationRecord::new(
    test_id(42),
    "test transformation without accuracy",
    OperationKindRecord::Transformation,
    epsg(1033),
    "Position Vector transformation (geocentric domain)",
    &HELMERT_PARAMETERS,
    true,
)
.with_crs_pair(test_id(20), test_id(21));

/// A deprecated transformation naming its successor.
const OLD_TRANSFORMATION: OperationRecord = OperationRecord::new(
    test_id(43),
    "test transformation (old)",
    OperationKindRecord::Transformation,
    epsg(1033),
    "Position Vector transformation (geocentric domain)",
    &HELMERT_PARAMETERS,
    true,
)
.with_crs_pair(test_id(20), test_id(21))
.with_accuracy_m(DecimalValue::new("2.0"))
.with_status(RecordStatus::Deprecated {
    successors: &[epsg(1238)],
    reason: Some("test deprecation"),
    date: None,
});

/// A transformation whose method the registry marks not reversible.
const ONE_WAY_TRANSFORMATION: OperationRecord = OperationRecord::new(
    test_id(44),
    "test one-way transformation",
    OperationKindRecord::Transformation,
    epsg(1033),
    "Position Vector transformation (geocentric domain)",
    &HELMERT_PARAMETERS,
    false,
)
.with_crs_pair(test_id(20), test_id(21))
.with_accuracy_m(DecimalValue::new("2.0"));

const OPERATIONS_ALL: [OperationRecord; 6] = [
    WGS72_TO_WGS84,
    PROJECTION_CONVERSION,
    GRID_TRANSFORMATION,
    UNSTATED_ACCURACY,
    OLD_TRANSFORMATION,
    ONE_WAY_TRANSFORMATION,
];

// ===========================================================================
// The tables and the catalog
// ===========================================================================

/// The test catalog's identity, with an acknowledgment and a terms
/// pointer so the identity surfaces can be asserted.
const TEST_IDENTITY: CatalogIdentity = CatalogIdentity::new(
    "Test Dataset",
    "1.0",
    "geodesia-tests",
    "0.0.0",
    Completeness::Complete,
)
.with_acknowledgment("test acknowledgment text")
.with_terms("https://example.invalid/terms");

/// The whole test catalog's tables.
pub static TABLES: CatalogTables = CatalogTables::new(
    TEST_IDENTITY,
    &UNITS,
    &ELLIPSOIDS,
    &PRIME_MERIDIANS,
    &DATUMS,
    &CRSS,
    &OPERATIONS_ALL,
);

/// The compile-time assertion a data crate carries: the test
/// world's tables validate in a `const` evaluation.
const _: () = match geodesia::catalog::validate::validate_tables(&TABLES) {
    Ok(()) => (),
    Err(_) => panic!("invalid test world record"),
};

/// The record-backed catalog over the test tables.
pub fn record_catalog() -> RecordCatalog {
    match RecordCatalog::new(&TABLES) {
        Ok(catalog) => catalog,
        Err(error) => panic!("the test tables must validate: {error}"),
    }
}

/// An engine identity under the TEST authority.
pub fn test_object_id(code: u32) -> geodesia::ObjectId {
    let authority = match geodesia::Authority::custom("TEST") {
        Ok(authority) => authority,
        Err(error) => panic!("test authority must be valid: {error}"),
    };
    geodesia::ObjectId::new(authority, geodesia::Code::Numeric(code))
}
