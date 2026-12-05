// tests/common/mod.rs

// ===========================================================================
// The shared test world of hand-built CRSs, interfaces, and steps, all made
// through the normal validated paths. Values are source-traced where they
// restate registry facts, and everything else is synthetic test data under
// the GEODESIA-TEST authority.
// ===========================================================================

// Each test suite uses the slice of this world it needs.
#![allow(dead_code)]

use geodesia::catalog::core as cat;
use geodesia::{
    Authority, Axis, AxisDirection, CartesianCs, Code, ConversionRecord, Crs, EllipsoidalCs,
    Method, ObjectId, PipelineConstructionError, Step, Unit, UnitConversionParams,
};

/// The magnitude of `x`: its sign bit cleared. The engine takes its
/// absolute value from one source of exact operations and the crate lint
/// refuses `f64::abs`, so the tests clear the bit directly. The operation
/// is exact and its bits equal `f64::abs` on every input.
pub fn magnitude(x: f64) -> f64 {
    f64::from_bits(x.to_bits() & 0x7FFF_FFFF_FFFF_FFFF)
}

/// A test-world identity under the custom authority.
pub fn local_id(code: &str) -> ObjectId {
    let authority = match Authority::custom("GEODESIA-TEST") {
        Ok(authority) => authority,
        Err(error) => panic!("test authority must be valid: {error}"),
    };
    let code = match Code::text(code) {
        Ok(code) => code,
        Err(error) => panic!("test code must be valid: {error}"),
    };
    ObjectId::new(authority, code)
}

pub fn ok<T>(result: Result<T, PipelineConstructionError>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("construction must succeed: {error}"),
    }
}

// ===========================================================================
// Interfaces
// ===========================================================================

/// Latitude north, longitude east, degrees (the EPSG:4326 order).
pub fn lat_lon_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::North, cat::degree().clone()),
        Axis::new(AxisDirection::East, cat::degree().clone()),
    ]
}

/// Longitude east, latitude north, degrees (the OGC:CRS84 order).
pub fn lon_lat_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, cat::degree().clone()),
        Axis::new(AxisDirection::North, cat::degree().clone()),
    ]
}

/// Easting, northing in the given linear unit.
pub fn east_north_axes(unit: &Unit) -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, unit.clone()),
        Axis::new(AxisDirection::North, unit.clone()),
    ]
}

/// Longitude, latitude, and ellipsoidal height up in meters (degrees
/// horizontal), a lon-lat-ordered geographic 3D interface.
pub fn lon_lat_height_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, cat::degree().clone()),
        Axis::new(AxisDirection::North, cat::degree().clone()),
        Axis::new(AxisDirection::Up, cat::meter().clone()),
    ]
}

/// Latitude, longitude, ellipsoidal height up in meters (the EPSG:4979
/// order).
pub fn lat_lon_height_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::North, cat::degree().clone()),
        Axis::new(AxisDirection::East, cat::degree().clone()),
        Axis::new(AxisDirection::Up, cat::meter().clone()),
    ]
}

fn ellipsoidal(axes: Vec<Axis>) -> EllipsoidalCs {
    match EllipsoidalCs::new(axes) {
        Ok(cs) => cs,
        Err(error) => panic!("test CS must be valid: {error}"),
    }
}

fn cartesian(axes: Vec<Axis>) -> CartesianCs {
    match CartesianCs::new(axes) {
        Ok(cs) => cs,
        Err(error) => panic!("test CS must be valid: {error}"),
    }
}

// ===========================================================================
// Test-world CRSs
// ===========================================================================

/// EPSG:4269 (NAD83 geographic 2D), hand-built over the catalog's NAD83
/// frame. Source for the definition: EPSG Geodetic Parameter Dataset, CRS
/// 4269 (datum 6269; latitude north then longitude east, degrees),
/// verified against the registry's WKT renderings.
pub fn crs_4269() -> Crs {
    let built = Crs::geographic(
        ObjectId::epsg(4269),
        cat::nad83().clone(),
        ellipsoidal(lat_lon_axes()),
    )
    .build();
    match built {
        Ok(crs) => crs,
        Err(error) => panic!("EPSG:4269 must build: {error}"),
    }
}

/// A test-world sibling of EPSG:6543 with easting and northing in meters.
/// It has the same datum and base, with its defining conversion
/// abbreviated to the method identity (these tests validate interfaces,
/// not conversion content).
pub fn nc_meter_crs() -> Crs {
    let base = geodesia::GeographicBase::new(
        ObjectId::epsg(6318),
        cat::nad83_2011().clone(),
        ellipsoidal(lat_lon_axes()),
    );
    let conversion = ConversionRecord::new(ObjectId::epsg(9802), Vec::new());
    let built = Crs::projected(
        local_id("nc-meter"),
        base,
        conversion,
        cartesian(east_north_axes(cat::meter())),
    )
    .build();
    match built {
        Ok(crs) => crs,
        Err(error) => panic!("test CRS must build: {error}"),
    }
}

/// A lon-lat-ordered geographic 3D CRS over the WGS 84 ensemble (the
/// CRS84 axis order with an ellipsoidal height), for the geographic-3D
/// horizontal swap against EPSG:4979.
pub fn lon_lat_height_crs() -> Crs {
    let built = Crs::geographic(
        local_id("lon-lat-height"),
        cat::wgs84_ensemble().clone(),
        ellipsoidal(lon_lat_height_axes()),
    )
    .build();
    match built {
        Ok(crs) => crs,
        Err(error) => panic!("test CRS must build: {error}"),
    }
}

/// A geographic 3D CRS whose vertical axis points down (depth), for the
/// height-depth flip.
pub fn lat_lon_depth_crs() -> Crs {
    let built = Crs::geographic(
        local_id("lat-lon-depth"),
        cat::wgs84_ensemble().clone(),
        ellipsoidal(vec![
            Axis::new(AxisDirection::North, cat::degree().clone()),
            Axis::new(AxisDirection::East, cat::degree().clone()),
            Axis::new(AxisDirection::Down, cat::meter().clone()),
        ]),
    )
    .build();
    match built {
        Ok(crs) => crs,
        Err(error) => panic!("test CRS must build: {error}"),
    }
}

/// EPSG:4979's own interface, as a CRS value from the catalog.
pub fn crs_4979() -> &'static Crs {
    cat::wgs84_geographic_3d()
}

// ===========================================================================
// Steps
// ===========================================================================

/// The 2D axis swap over the CRS84 order (lon-lat in, lat-lon out).
pub fn swap_step_crs84_to_4326() -> Step {
    ok(Step::new(
        Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
        lon_lat_axes(),
        None,
    ))
}

/// The ftUS-to-meter easting/northing conversion (both axes).
pub fn ftus_to_meter_step() -> Step {
    let pairs = ok(UnitConversionParams::new(vec![
        (cat::us_survey_foot().clone(), cat::meter().clone()),
        (cat::us_survey_foot().clone(), cat::meter().clone()),
    ]));
    ok(Step::new(
        Method::UnitConversion(pairs),
        east_north_axes(cat::us_survey_foot()),
        None,
    ))
}

/// The meter-to-ftUS easting/northing conversion (both axes).
pub fn meter_to_ftus_step() -> Step {
    let pairs = ok(UnitConversionParams::new(vec![
        (cat::meter().clone(), cat::us_survey_foot().clone()),
        (cat::meter().clone(), cat::us_survey_foot().clone()),
    ]));
    ok(Step::new(
        Method::UnitConversion(pairs),
        east_north_axes(cat::meter()),
        None,
    ))
}

/// The identity unit conversion over the 4326 interface (degree to degree
/// on both axes). It is a valid, definitionally exact step that changes
/// nothing, used where a pipeline between identical interfaces needs a
/// step.
pub fn identity_degree_step() -> Step {
    let pairs = ok(UnitConversionParams::new(vec![
        (cat::degree().clone(), cat::degree().clone()),
        (cat::degree().clone(), cat::degree().clone()),
    ]));
    ok(Step::new(
        Method::UnitConversion(pairs),
        lat_lon_axes(),
        None,
    ))
}
