// src/catalog/core.rs

//! The core catalog and its named constants.
//!
//! Every numeric value in this module is source-traced in a comment
//! beside it and verified against the named source. The entries are
//! independently sourced facts (authority registry entries, IOGP
//! Guidance Note 7-2, agency publications); no EPSG-derived dataset ships
//! in this crate.
//!
//! A small, independently sourced catalog of well-known geodetic objects
//! (units, ellipsoids, the Greenwich prime meridian, reference frames,
//! and a small set of coordinate reference systems). The catalog is one
//! `static`, built entirely at compile time through the crate-private
//! `catalog_entry!` confinement, so an entry that violates a construction
//! rule is a compile error, never a runtime panic. A named constant is a
//! reference into the catalog's own tables (one source of truth, two
//! spellings), so a constant and the catalog lookup for the same identity
//! return the same `'static` object, and the two cannot drift.
//!
//! Constants carry the authority's own names, never invented ones, and an
//! entry exists only when it is independently sourced and needed; there
//! are no vanity entries.

use crate::authority::{Authority, Code, ObjectId};
use crate::axis::{Axis, AxisDirection, CartesianCs, EllipsoidalCs};
use crate::catalog::CatalogData;
use crate::crs::{ConversionParameter, ConversionRecord, Crs, CrsDefinition, GeographicBase};
use crate::datum::{EnsembleInfo, Epoch, GeodeticDatum};
use crate::ellipsoid::Ellipsoid;
use crate::extent::{Extent, GeographicBbox};
use crate::method::Step;
use crate::prime_meridian::PrimeMeridian;
use crate::unit::Unit;

/// The core catalog, as the identity-keyed lookup handle.
#[must_use]
pub fn core_catalog() -> &'static CatalogData {
    &CORE
}

// ===========================================================================
// The core catalog's identity and name tables
// ===========================================================================
// The trait's entries carry each object's authority name. The names are
// the ones the entries beside them already document (registry names,
// verified with each entry's own sources); the tables index by each
// table's key order, like the named constants, and the catalog-integrity
// tests assert the positions.

/// The core catalog's identity: it versions with the crate, so its release
/// is the crate version, and it carries no external terms.
pub(crate) static CORE_IDENTITY: crate::catalog::CatalogIdentity =
    crate::catalog::CatalogIdentity {
        dataset: "core catalog",
        release: env!("CARGO_PKG_VERSION"),
        crate_name: "geodesia",
        crate_version: env!("CARGO_PKG_VERSION"),
        completeness: crate::catalog::Completeness::Complete,
        acknowledgment: None,
        terms: None,
    };

/// Unit names, in the unit table's order (9001, 9003, 9102, 9201). The
/// authority spells its length unit "metre"; the engine's own identifiers
/// stay American.
pub(crate) const UNIT_NAMES: [&str; 4] = ["metre", "US survey foot", "degree", "unity"];

/// Ellipsoid names, in the ellipsoid table's order (7019, 7030).
pub(crate) const ELLIPSOID_NAMES: [&str; 2] = ["GRS 1980", "WGS 84"];

/// Prime meridian names (8901).
pub(crate) const PRIME_MERIDIAN_NAMES: [&str; 1] = ["Greenwich"];

/// Datum names, in the datum table's order (1116, 1383, 6269, 6322,
/// 6326).
pub(crate) const DATUM_NAMES: [&str; 5] = [
    "NAD83 (National Spatial Reference System 2011)",
    "World Geodetic System 1984 (G2296)",
    "North American Datum 1983",
    "World Geodetic System 1972",
    "World Geodetic System 1984 ensemble",
];

/// CRS names, in the CRS table's order (3857, 4326, 4978, 4979, 6318,
/// 6543, OGC:CRS84).
pub(crate) const CRS_NAMES: [&str; 7] = [
    "WGS 84 / Pseudo-Mercator",
    "WGS 84",
    "WGS 84",
    "WGS 84",
    "NAD83(2011)",
    "NAD83(2011) / North Carolina (ftUS)",
    "WGS 84 longitude-latitude",
];

/// The one transformation entry's name (EPSG:1238).
pub(crate) const WGS72_TO_WGS84_NAME: &str = "WGS 72 to WGS 84";

// ===========================================================================
// Component values, one spelling per sourced fact
// ===========================================================================
// Each `const` item below is the single spelling of a sourced value; the
// catalog tables and every embedded use (an axis's unit, a datum's
// ellipsoid) copy from it, so a sourced number is written once.

// Meter (EPSG:9001), the SI base unit of length, factor 1 by identity.
// Source: EPSG Geodetic Parameter Dataset, unit of measure 9001
// ("metre"); verified against the registry's WKT renderings
// (UNIT["metre",1,AUTHORITY["EPSG","9001"]]).
const METER_UNIT: Unit = catalog_entry!(Unit::linear_static(ObjectId::epsg(9001), 1.0));

// Degree (EPSG:9102), exactly pi/180 radians by definition. Source:
// EPSG Geodetic Parameter Dataset, unit of measure 9102 ("degree");
// verified against the registry's WKT renderings, which print the
// factor as 0.0174532925199433 (= pi/180 to the printed digits). Stored
// as the f64 evaluation of pi/180, the exact intent.
const DEGREE_UNIT: Unit = catalog_entry!(Unit::angular_static(
    ObjectId::epsg(9102),
    ::core::f64::consts::PI / 180.0
));

// US survey foot (EPSG:9003), exactly 1200/3937 m by definition (U.S.
// definition of 1893, retained by the registry as unit 9003). Source:
// EPSG Geodetic Parameter Dataset, unit of measure 9003 ("US survey
// foot"); verified against the registry's WKT renderings, which print
// 0.304800609601219 (= 1200/3937 to the printed digits). Stored as the
// f64 evaluation of the exact ratio.
const US_SURVEY_FOOT_UNIT: Unit =
    catalog_entry!(Unit::linear_static(ObjectId::epsg(9003), 1200.0 / 3937.0));

// Unity, the dimensionless scale unit in which a projection's "Scale
// factor at natural origin" is stated. Source: the value (factor 1) is
// definitional, unity being the base unit for scale, as IOGP Report
// 430-2 v2.0 states in its 3201 note. EPSG:9201 is carried as an
// identity only. The registry's WKT renderings (SCALEUNIT["unity",1])
// and the GIGS predefined-unit library (GIGS 2201, dataset 2.1.0, EPSG
// 10.019) are verification targets for identity and value, never
// sources.
const UNITY_UNIT: Unit = catalog_entry!(Unit::scale_static(ObjectId::epsg(9201), 1.0));

// GRS 1980 (EPSG:7019), with a = 6378137 m and 1/f = 298.257222101.
// Sources: EPSG Geodetic Parameter Dataset, ellipsoid 7019 ("GRS 1980",
// derived from the IUGG 1979 defining constants); H. Moritz, "Geodetic
// Reference System 1980", Bulletin Geodesique. Verified against the
// registry's WKT renderings.
const GRS80_ELLIPSOID: Ellipsoid = catalog_entry!(Ellipsoid::from_inverse_flattening_static(
    ObjectId::epsg(7019),
    6_378_137.0,
    298.257_222_101
));

// WGS 84 (EPSG:7030), with a = 6378137 m and 1/f = 298.257223563.
// Sources: EPSG Geodetic Parameter Dataset, ellipsoid 7030 ("WGS 84");
// NIMA TR8350.2 (the WGS 84 defining document). Verified against the
// registry's WKT renderings.
const WGS84_ELLIPSOID_VALUE: Ellipsoid = catalog_entry!(Ellipsoid::from_inverse_flattening_static(
    ObjectId::epsg(7030),
    6_378_137.0,
    298.257_223_563
));

// WGS 72 ellipsoid (EPSG:7043), with a = 6378135 m and 1/f = 298.26.
// Embedded by value in the WGS 72 datum with its own identity, and
// deliberately not a standalone catalog entry, because nothing else in
// the catalog needs it. Source: EPSG Geodetic Parameter Dataset,
// ellipsoid 7043 (SPHEROID["WGS 72",6378135,298.26]); verified against
// the registry's WKT renderings.
const WGS72_ELLIPSOID: Ellipsoid = catalog_entry!(Ellipsoid::from_inverse_flattening_static(
    ObjectId::epsg(7043),
    6_378_135.0,
    298.26
));

// Greenwich (EPSG:8901), longitude 0 degrees by definition. Source:
// EPSG Geodetic Parameter Dataset, prime meridian 8901 ("Greenwich");
// verified against the registry's WKT renderings
// (PRIMEM["Greenwich",0,AUTHORITY["EPSG","8901"]]).
const GREENWICH_PM: PrimeMeridian = catalog_entry!(PrimeMeridian::new_static(
    ObjectId::epsg(8901),
    0.0,
    DEGREE_UNIT
));

// ===========================================================================
// Reference frame values
// ===========================================================================

// World Geodetic System 1984 ensemble (EPSG:6326), a datum ensemble
// over the WGS 84 realizations with ensemble accuracy 2.0 m, on the WGS
// 84 ellipsoid and Greenwich. Source: EPSG Geodetic Parameter Dataset,
// datum 6326; verified against the registry's WKT2 renderings
// (ENSEMBLE[...,ENSEMBLEACCURACY[2.0],ID["EPSG",6326]]).
const WGS84_ENSEMBLE_DATUM: GeodeticDatum = catalog_entry!(GeodeticDatum::new_static(
    ObjectId::epsg(6326),
    WGS84_ELLIPSOID_VALUE,
    GREENWICH_PM,
    Some(EnsembleInfo::new_static(2.0)),
    None,
));

// World Geodetic System 1984 (G2296) (EPSG:1383), a dynamic frame with
// frame reference epoch 2024.0, on the WGS 84 ellipsoid and Greenwich.
// Sources: EPSG Geodetic Parameter Dataset, datum 1383
// (DYNAMIC[FRAMEEPOCH[2024]]); NGA Office of Geomatics press release
// NGA-U-2023-02846 ("WGS 84 (G2296) Terrestrial Reference Frame
// Realization"). Verified against the registry's WKT2 renderings.
const WGS84_G2296_DATUM: GeodeticDatum = catalog_entry!(GeodeticDatum::new_static(
    ObjectId::epsg(1383),
    WGS84_ELLIPSOID_VALUE,
    GREENWICH_PM,
    None,
    Some(Epoch::new_static(2024.0)),
));

// North American Datum 1983 (EPSG:6269), a single reference frame on
// GRS 1980 and Greenwich (the registry publishes no NAD83 datum
// ensemble). Source: EPSG Geodetic Parameter Dataset, datum 6269
// ("North American Datum 1983", type GeodeticReferenceFrame); verified
// against the registry's WKT and PROJJSON renderings (EPSG database
// 12.013).
const NAD83_DATUM: GeodeticDatum = catalog_entry!(GeodeticDatum::new_static(
    ObjectId::epsg(6269),
    GRS80_ELLIPSOID,
    GREENWICH_PM,
    None,
    None,
));

// NAD83 (National Spatial Reference System 2011) (EPSG:1116), a static
// realization on GRS 1980 and Greenwich. The registry records
// ANCHOREPOCH[2010], an anchor epoch, which is not a dynamic frame's
// reference epoch, so no frame epoch is set here. Source: EPSG Geodetic
// Parameter Dataset, datum 1116; verified against the registry's WKT2
// renderings.
const NAD83_2011_DATUM: GeodeticDatum = catalog_entry!(GeodeticDatum::new_static(
    ObjectId::epsg(1116),
    GRS80_ELLIPSOID,
    GREENWICH_PM,
    None,
    None,
));

// World Geodetic System 1972 (EPSG:6322), a dynamic frame with frame
// reference epoch 1972.0, on the WGS 72 ellipsoid (EPSG:7043, embedded
// above) and Greenwich. Source: EPSG Geodetic Parameter Dataset, datum
// 6322 (DYNAMIC[FRAMEEPOCH[1972]]); verified against the registry's WKT
// renderings.
const WGS72_DATUM: GeodeticDatum = catalog_entry!(GeodeticDatum::new_static(
    ObjectId::epsg(6322),
    WGS72_ELLIPSOID,
    GREENWICH_PM,
    None,
    Some(Epoch::new_static(1972.0)),
));

// ===========================================================================
// Coordinate systems used by the catalog's CRSs
// ===========================================================================

// Ellipsoidal 2D, latitude north then longitude east, both in degrees
// (the registry's CS 6422, used by EPSG:4326 and EPSG:6318). Verified
// against the registry's WKT2 renderings (AXIS["geodetic
// latitude (Lat)",north,ORDER[1]] / AXIS["geodetic longitude
// (Lon)",east,ORDER[2]], degree).
const LAT_LON_AXES: &[Axis] = catalog_entry!(&[
    Axis::new(AxisDirection::North, DEGREE_UNIT),
    Axis::new(AxisDirection::East, DEGREE_UNIT),
]);
const LAT_LON_DEGREES: EllipsoidalCs = catalog_entry!(EllipsoidalCs::new_static(LAT_LON_AXES));

// Ellipsoidal 2D, longitude east then latitude north, both in degrees,
// which is the OGC CRS84 axis order. Source: OGC definition of CRS84
// ("WGS 84 longitude-latitude", urn:ogc:def:crs:OGC:1.3:CRS84);
// verified against the registry.
const LON_LAT_AXES: &[Axis] = catalog_entry!(&[
    Axis::new(AxisDirection::East, DEGREE_UNIT),
    Axis::new(AxisDirection::North, DEGREE_UNIT),
]);
const LON_LAT_DEGREES: EllipsoidalCs = catalog_entry!(EllipsoidalCs::new_static(LON_LAT_AXES));

// Ellipsoidal 3D, latitude north and longitude east in degrees,
// ellipsoidal height up in meters (the registry's CS 6423, used by
// EPSG:4979). Verified against the registry's renderings
// (axes Lat/Lon/h; north, east, up; degree, degree, "metre").
const LAT_LON_HEIGHT_AXES: &[Axis] = catalog_entry!(&[
    Axis::new(AxisDirection::North, DEGREE_UNIT),
    Axis::new(AxisDirection::East, DEGREE_UNIT),
    Axis::new(AxisDirection::Up, METER_UNIT),
]);
const LAT_LON_HEIGHT: EllipsoidalCs =
    catalog_entry!(EllipsoidalCs::new_static(LAT_LON_HEIGHT_AXES));

// Cartesian 3D geocentric, X/Y/Z in meters (the registry's CS 6500,
// used by EPSG:4978). Verified against the registry's
// renderings (axes X/Y/Z; geocentricX/geocentricY/geocentricZ, "metre").
const GEOCENTRIC_AXES: &[Axis] = catalog_entry!(&[
    Axis::new(AxisDirection::GeocentricX, METER_UNIT),
    Axis::new(AxisDirection::GeocentricY, METER_UNIT),
    Axis::new(AxisDirection::GeocentricZ, METER_UNIT),
]);
const GEOCENTRIC_METERS: CartesianCs = catalog_entry!(CartesianCs::new_static(GEOCENTRIC_AXES));

// Cartesian 2D, easting east then northing north, in meters (the
// registry's CS 4400). Verified against the registry's renderings of
// EPSG:3857 (AXIS["Easting",EAST] / AXIS["Northing",NORTH]).
const EASTING_NORTHING_METER_AXES: &[Axis] = catalog_entry!(&[
    Axis::new(AxisDirection::East, METER_UNIT),
    Axis::new(AxisDirection::North, METER_UNIT),
]);
const EASTING_NORTHING_METERS: CartesianCs =
    catalog_entry!(CartesianCs::new_static(EASTING_NORTHING_METER_AXES));

// Cartesian 2D, easting east then northing north, in US survey feet
// (the registry's CS 4497). Verified against the registry's renderings
// of EPSG:6543 (AXIS["Easting",EAST] / AXIS["Northing",NORTH]).
const EASTING_NORTHING_FTUS_AXES: &[Axis] = catalog_entry!(&[
    Axis::new(AxisDirection::East, US_SURVEY_FOOT_UNIT),
    Axis::new(AxisDirection::North, US_SURVEY_FOOT_UNIT),
]);
const EASTING_NORTHING_FTUS: CartesianCs =
    catalog_entry!(CartesianCs::new_static(EASTING_NORTHING_FTUS_AXES));

// World extent (the registry's area 1262, "World"), longitude -180..180
// and latitude -90..90. Verified against the registry's renderings
// (BBOX[-90,-180,90,180]; the registry's BBOX order is south, west,
// north, east).
const WORLD_BBOX: Extent = catalog_entry!(Extent::BoundingBox(GeographicBbox::new_static(
    -180.0, -90.0, 180.0, 90.0
)));

// OGC:CRS84, the one non-EPSG identity in the core catalog. The code
// literal is validated at compile time through the text twin.
const CRS84_ID: ObjectId =
    catalog_entry!(ObjectId::new(Authority::OGC, Code::text_static("CRS84")));

// The Popular Visualisation Pseudo Mercator conversion parameters of
// EPSG:3857 (conversion 3856, method 1024). All four are zero. Sources
// sit beside the EPSG:3857 entry below.
const PSEUDO_MERCATOR_PARAMETERS: &[ConversionParameter] = catalog_entry!(&[
    ConversionParameter::new_static("Latitude of natural origin", 0.0, DEGREE_UNIT),
    ConversionParameter::new_static("Longitude of natural origin", 0.0, DEGREE_UNIT),
    ConversionParameter::new_static("False easting", 0.0, METER_UNIT),
    ConversionParameter::new_static("False northing", 0.0, METER_UNIT),
]);

// The "SPCS83 North Carolina zone (US survey foot)" conversion
// parameters of EPSG:6543 (method 9802). Sources and the sexagesimal
// conversion table beside the EPSG:6543 entry below.
const NORTH_CAROLINA_PARAMETERS: &[ConversionParameter] = catalog_entry!(&[
    ConversionParameter::new_static("Latitude of false origin", 33.75, DEGREE_UNIT),
    ConversionParameter::new_static("Longitude of false origin", -79.0, DEGREE_UNIT),
    ConversionParameter::new_static(
        "Latitude of 1st standard parallel",
        36.0 + 10.0 / 60.0,
        DEGREE_UNIT,
    ),
    ConversionParameter::new_static(
        "Latitude of 2nd standard parallel",
        34.0 + 20.0 / 60.0,
        DEGREE_UNIT,
    ),
    ConversionParameter::new_static("Easting at false origin", 2_000_000.0, US_SURVEY_FOOT_UNIT),
    ConversionParameter::new_static("Northing at false origin", 0.0, US_SURVEY_FOOT_UNIT),
]);

// ===========================================================================
// The catalog, one static with every table sorted under the identity
// key
// ===========================================================================
// Table order is the crate-private identity key's order (EPSG before
// OGC; numeric codes by value). The compile-time check in `from_static`
// rejects any other order, and the named constants below index by that
// order. CRS source traces sit beside each entry.

// Units: EPSG 9001 (meter), 9003 (US survey foot), 9102 (degree),
// 9201 (unity).
// Units: EPSG 9001 (meter), 9003 (US survey foot), 9102 (degree),
// 9201 (unity).
const UNIT_TABLE: &[Unit] =
    catalog_entry!(&[METER_UNIT, US_SURVEY_FOOT_UNIT, DEGREE_UNIT, UNITY_UNIT]);

// Ellipsoids: EPSG 7019 (GRS 1980) and 7030 (WGS 84). The registry's
// deprecated Popular Visualisation Sphere (EPSG:7059) is deliberately
// not a core entry: the Pseudo Mercator method takes its sphere radius
// from the ellipsoid's semi-major axis, and the identity is answered,
// reported deprecated, by an EPSG data catalog.
const ELLIPSOID_TABLE: &[Ellipsoid] = catalog_entry!(&[GRS80_ELLIPSOID, WGS84_ELLIPSOID_VALUE]);

// Prime meridians: EPSG 8901 (Greenwich).
const PRIME_MERIDIAN_TABLE: &[PrimeMeridian] = catalog_entry!(&[GREENWICH_PM]);

// Datums: EPSG 1116 (NAD83(2011)), 1383 (WGS 84 (G2296)),
// 6269 (NAD83), 6322 (WGS 72), 6326 (WGS 84 ensemble).
const DATUM_TABLE: &[GeodeticDatum] = catalog_entry!(&[
    NAD83_2011_DATUM,
    WGS84_G2296_DATUM,
    NAD83_DATUM,
    WGS72_DATUM,
    WGS84_ENSEMBLE_DATUM,
]);

// CRSs: EPSG 3857, 4326, 4978, 4979, 6318, 6543, then OGC:CRS84.
const CRS_TABLE: &[Crs] = catalog_entry!(&[
    // WGS 84 / Pseudo-Mercator (EPSG:3857), projected on EPSG:4326 (WGS
    // 84 ensemble datum) through the Popular Visualisation Pseudo
    // Mercator conversion (method EPSG:1024), easting/northing in
    // meters. All four parameters are zero (latitude and longitude of
    // natural origin 0 degrees, false easting and false northing 0 m).
    // Extent: world between 85.06 degrees south and north
    // (BBOX[-85.06,-180,85.06,180]). Sources: EPSG Geodetic Parameter
    // Dataset, CRS 3857, conversion 3856, method 1024; IOGP Guidance
    // Note 7-2 (the Popular Visualisation Pseudo Mercator worked
    // example states latO = lonO = 0, FE = FN = 0 m). Verified against
    // the registry's WKT2 renderings.
    Crs::new_static(
        ObjectId::epsg(3857),
        CrsDefinition::Projected {
            base: GeographicBase::new(ObjectId::epsg(4326), WGS84_ENSEMBLE_DATUM, LAT_LON_DEGREES),
            conversion: ConversionRecord::new_static(
                ObjectId::epsg(1024),
                PSEUDO_MERCATOR_PARAMETERS,
            ),
            cs: EASTING_NORTHING_METERS,
        },
        Some(Extent::BoundingBox(GeographicBbox::new_static(
            -180.0, -85.06, 180.0, 85.06,
        ))),
    ),
    // WGS 84 geographic 2D (EPSG:4326): WGS 84 ensemble datum,
    // latitude then longitude in degrees, world extent. Source:
    // EPSG Geodetic Parameter Dataset, CRS 4326; verified against
    // the registry's WKT2 renderings.
    Crs::new_static(
        ObjectId::epsg(4326),
        CrsDefinition::Geographic {
            datum: WGS84_ENSEMBLE_DATUM,
            cs: LAT_LON_DEGREES,
        },
        Some(WORLD_BBOX),
    ),
    // WGS 84 geocentric (EPSG:4978): WGS 84 ensemble datum,
    // geocentric X/Y/Z in meters, world extent. Source: EPSG
    // Geodetic Parameter Dataset, CRS 4978; verified against the
    // registry's renderings.
    Crs::new_static(
        ObjectId::epsg(4978),
        CrsDefinition::Geocentric {
            datum: WGS84_ENSEMBLE_DATUM,
            cs: GEOCENTRIC_METERS,
        },
        Some(WORLD_BBOX),
    ),
    // WGS 84 geographic 3D (EPSG:4979): WGS 84 ensemble datum,
    // latitude, longitude, ellipsoidal height, world extent.
    // Source: EPSG Geodetic Parameter Dataset, CRS 4979; verified
    // against the registry's renderings.
    Crs::new_static(
        ObjectId::epsg(4979),
        CrsDefinition::Geographic {
            datum: WGS84_ENSEMBLE_DATUM,
            cs: LAT_LON_HEIGHT,
        },
        Some(WORLD_BBOX),
    ),
    // NAD83(2011) geographic 2D (EPSG:6318): NAD83(2011) datum,
    // latitude then longitude in degrees. Area of use crosses the
    // antimeridian (Aleutian Islands):
    // BBOX[14.92,167.65,74.71,-63.88] in the registry's south,
    // west, north, east order. Source: EPSG Geodetic Parameter
    // Dataset, CRS 6318; verified against the registry's
    // WKT2/PROJJSON renderings.
    Crs::new_static(
        ObjectId::epsg(6318),
        CrsDefinition::Geographic {
            datum: NAD83_2011_DATUM,
            cs: LAT_LON_DEGREES,
        },
        Some(Extent::BoundingBox(GeographicBbox::new_static(
            167.65, 14.92, -63.88, 74.71,
        ))),
    ),
    // NAD83(2011) / North Carolina (ftUS) (EPSG:6543), projected on
    // EPSG:6318 (NAD83(2011) datum) through the conversion "SPCS83
    // North Carolina zone (US survey foot)", method Lambert Conic
    // Conformal (2SP) (EPSG:9802); easting/northing in US survey
    // feet. Parameters (registry values, sexagesimal converted to
    // degrees exactly):
    //   Latitude of false origin            33°45'N  = 33.75 degrees
    //   Longitude of false origin           79°00'W  = -79 degrees
    //   Latitude of 1st standard parallel   36°10'N  = 36 + 10/60 degrees
    //   Latitude of 2nd standard parallel   34°20'N  = 34 + 20/60 degrees
    //   Easting at false origin             2 000 000 ftUS
    //   Northing at false origin            0 ftUS
    // Extent: BBOX[33.83,-84.33,36.59,-75.38] (south, west, north,
    // east). Source: EPSG Geodetic Parameter Dataset, CRS 6543;
    // verified against the registry's WKT2 rendering and its PROJ
    // rendering (+lat_0=33.75 +lon_0=-79 +lat_1=36.1666666666667
    // +lat_2=34.3333333333333 +x_0=609601.219202438 m = exactly
    // 2 000 000 US survey feet +y_0=0).
    Crs::new_static(
        ObjectId::epsg(6543),
        CrsDefinition::Projected {
            base: GeographicBase::new(ObjectId::epsg(6318), NAD83_2011_DATUM, LAT_LON_DEGREES),
            conversion: ConversionRecord::new_static(
                ObjectId::epsg(9802),
                NORTH_CAROLINA_PARAMETERS,
            ),
            cs: EASTING_NORTHING_FTUS,
        },
        Some(Extent::BoundingBox(GeographicBbox::new_static(
            -84.33, 33.83, -75.38, 36.59,
        ))),
    ),
    // OGC CRS84 ("WGS 84 longitude-latitude"), the same WGS 84 ensemble
    // datum as EPSG:4326 with longitude first and world extent. Source:
    // OGC, urn:ogc:def:crs:OGC:1.3:CRS84; verified against its
    // published rendering.
    Crs::new_static(
        CRS84_ID,
        CrsDefinition::Geographic {
            datum: WGS84_ENSEMBLE_DATUM,
            cs: LON_LAT_DEGREES,
        },
        Some(WORLD_BBOX),
    ),
]);

static CORE: CatalogData = catalog_entry!(CatalogData::from_static(
    UNIT_TABLE,
    ELLIPSOID_TABLE,
    PRIME_MERIDIAN_TABLE,
    DATUM_TABLE,
    CRS_TABLE,
));

// ===========================================================================
// Named constants, units
// ===========================================================================
// Each constant indexes the catalog's own table at the entry's key
// position (stated in the table above and re-asserted by the
// catalog-integrity tests), so the constant and the lookup return the
// same object.

/// Meter (EPSG:9001), the SI base unit of length.
#[must_use]
pub fn meter() -> &'static Unit {
    &CORE.units[0]
}

/// Degree (EPSG:9102), exactly pi/180 radians.
#[must_use]
pub fn degree() -> &'static Unit {
    &CORE.units[2]
}

/// US survey foot (EPSG:9003), exactly 1200/3937 meters. Distinct from
/// the international foot (exactly 0.3048 m); the two are never
/// conflated.
#[must_use]
pub fn us_survey_foot() -> &'static Unit {
    &CORE.units[1]
}

/// Unity (EPSG:9201), the scale unit a projection's scale factor is
/// stated in.
#[must_use]
pub fn unity() -> &'static Unit {
    &CORE.units[3]
}

// ===========================================================================
// Named constants, ellipsoids and prime meridian
// ===========================================================================

/// GRS 1980 ellipsoid (EPSG:7019).
#[must_use]
pub fn grs80() -> &'static Ellipsoid {
    &CORE.ellipsoids[0]
}

/// WGS 84 ellipsoid (EPSG:7030).
#[must_use]
pub fn wgs84_ellipsoid() -> &'static Ellipsoid {
    &CORE.ellipsoids[1]
}

/// Greenwich prime meridian (EPSG:8901): 0 degrees by definition.
#[must_use]
pub fn greenwich() -> &'static PrimeMeridian {
    &CORE.prime_meridians[0]
}

// ===========================================================================
// Named constants, reference frames
// ===========================================================================

/// World Geodetic System 1984 ensemble (EPSG:6326), a datum ensemble with
/// ensemble accuracy 2.0 m. The identity "WGS 84" without a realization
/// means this ensemble. Positioning better than the ensemble accuracy
/// requires choosing a member realization such as [`wgs84_g2296`].
#[must_use]
pub fn wgs84_ensemble() -> &'static GeodeticDatum {
    &CORE.datums[4]
}

/// World Geodetic System 1984 (G2296) (EPSG:1383), a dynamic member
/// realization of the WGS 84 ensemble with frame reference epoch 2024.0.
#[must_use]
pub fn wgs84_g2296() -> &'static GeodeticDatum {
    &CORE.datums[1]
}

/// North American Datum 1983 (EPSG:6269), as the registry publishes it, a
/// single reference frame (the registry defines no NAD83 datum ensemble).
/// The registry remarks that for sub-meter work it is superseded by later
/// NAD83 realizations such as [`nad83_2011`]. Which realization a loose
/// "NAD83" means is a question for transformation metadata, and it is
/// never answered silently.
#[must_use]
pub fn nad83() -> &'static GeodeticDatum {
    &CORE.datums[2]
}

/// NAD83 (National Spatial Reference System 2011) (EPSG:1116), a static
/// realization. The registry records its anchor epoch, 2010.0, which is
/// not a dynamic frame's reference epoch, so none is set here.
#[must_use]
pub fn nad83_2011() -> &'static GeodeticDatum {
    &CORE.datums[0]
}

/// World Geodetic System 1972 (EPSG:6322), a dynamic frame with frame
/// reference epoch 1972.0.
#[must_use]
pub fn wgs72() -> &'static GeodeticDatum {
    &CORE.datums[3]
}

// ===========================================================================
// Named constants, coordinate reference systems
// ===========================================================================

/// WGS 84 geographic 2D (EPSG:4326), latitude then longitude, in degrees.
/// Its datum is the WGS 84 ensemble.
#[must_use]
pub fn wgs84_geographic_2d() -> &'static Crs {
    &CORE.crss[1]
}

/// WGS 84 longitude-latitude (OGC:CRS84), the same datum as EPSG:4326
/// with the opposite axis order, longitude first. Same datum, same
/// ellipsoid, different identity, and coordinates are not interchangeable
/// with EPSG:4326 without an axis swap.
#[must_use]
pub fn ogc_crs84() -> &'static Crs {
    &CORE.crss[6]
}

/// WGS 84 geographic 3D (EPSG:4979), latitude and longitude in degrees,
/// then ellipsoidal height in meters.
#[must_use]
pub fn wgs84_geographic_3d() -> &'static Crs {
    &CORE.crss[3]
}

/// WGS 84 geocentric (EPSG:4978), geocentric X, Y, Z in meters.
#[must_use]
pub fn wgs84_geocentric() -> &'static Crs {
    &CORE.crss[2]
}

/// NAD83(2011) geographic 2D (EPSG:6318), latitude then longitude, in
/// degrees. Its area of use crosses the antimeridian (the Aleutian
/// Islands).
#[must_use]
pub fn nad83_2011_geographic_2d() -> &'static Crs {
    &CORE.crss[4]
}

/// WGS 84 / Pseudo-Mercator (EPSG:3857), the Web Mercator CRS, with easting and
/// northing in meters, defined on EPSG:4326 through the Popular
/// Visualisation Pseudo Mercator method.
#[must_use]
pub fn wgs84_pseudo_mercator() -> &'static Crs {
    &CORE.crss[0]
}

/// NAD83(2011) / North Carolina (ftUS) (EPSG:6543), the State Plane zone,
/// easting and northing in US survey feet, defined on EPSG:6318 through
/// Lambert Conic Conformal (2SP).
#[must_use]
pub fn nad83_2011_north_carolina_ftus() -> &'static Crs {
    &CORE.crss[5]
}

// ===========================================================================
// Named constants, coordinate transformations
// ===========================================================================

/// WGS 72 to WGS 84 (EPSG:1238), the Position Vector transformation in
/// the geocentric domain, from the WGS 72 frame (EPSG:6322) to the WGS
/// 84 ensemble (EPSG:6326), with a stated accuracy of 2.0 meters.
///
/// # The parameters and their sources
///
/// Translations (0, 0, 4.5) m, rotations (0, 0, 0.554) arc seconds, and
/// scale difference 0.219 parts per million, verbatim from IOGP
/// Guidance Note 7-2's statement of this transformation, which is also
/// its worked example for the Position Vector method. The defining
/// agency's publication, NIMA TR 8350.2 (Third Edition), Appendix E,
/// Table E.1, states the same transformation as geographic-domain
/// correction formulas and supplies the accuracy. Transformed
/// coordinates "should agree to within approximately ±2 meters" with
/// directly surveyed WGS 84 coordinates.
///
/// # The recasting is arithmetic, not reinterpretation
///
/// Table E.1's dh term 4.5 sin(phi) is a +4.5 m geocentric Z-shift; its
/// dlambda'' = 0.554 is the Z-rotation; its dr = 1.4 m scale term is
/// dr / a = 1.4 / 6378135 = 0.2195 ppm, which rounds to the 0.219 ppm
/// stated here. The Table's da and df terms are the WGS 72 to WGS 84
/// ellipsoid change, which a pipeline carries through the per-side
/// ellipsoids of its geographic/geocentric conversions, never through
/// Helmert parameters.
///
/// # Scope caution from the defining agency
///
/// TR 8350.2 instructs that its Table E.1 transformation "should be
/// used only when no other approach is applicable": a datum-shift
/// path through local geodetic datums, where one exists, is preferred
/// by the agency over this transformation.
///
/// # Extent
///
/// None, because the agency source states no area of use, and this
/// catalog never invents one.
// The entry's values pass the Helmert `const` validator inside
// `catalog_entry!`, so an invalid value is a compile error and the
// function body is infallible: the token can exist only where the checks
// passed (D81). No `expect` remains in this crate.
#[must_use]
pub fn wgs72_to_wgs84() -> Step {
    // Registry verification (never sourcing): EPSG transformation 1238
    // states this parameter set with scale difference 0.219 ppm and
    // accuracy 2.0 m; the registry's 1237 is a different transformation
    // (scale 0.2263 ppm). Verified against the registry.
    const ENTRY: crate::method::ValidatedHelmert =
        catalog_entry!(crate::method::validate_helmert_entry(
            crate::method::HelmertKind::PositionVector,
            [0.0, 0.0, 4.5],
            [0.0, 0.0, 0.554],
            0.219,
            crate::catalog::record::RecordId::new("EPSG", 6322),
            crate::catalog::record::RecordId::new("EPSG", 6326),
            2.0,
            crate::catalog::record::RecordId::new("EPSG", 1238),
        ));
    Step::from_validated_helmert(ENTRY)
}
