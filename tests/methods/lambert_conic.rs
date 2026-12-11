// tests/methods/lambert_conic.rs

//! Lambert Conic Conformal (EPSG:9802 and EPSG:9801): the three Guidance
//! Note 7-2 worked examples to their printed values, the degenerate
//! definitions refused with their fixed sentences, both poles, the
//! cone-image boundary, round trips, the stored-value probes
//! that pin the evaluation forms and the iteration count, and the record
//! boundary.
//!
//! The worked examples are NAD27 / Texas South Central (2SP, Clarke 1866
//! by a and b, grid in US survey feet), AGD66 / Vicgrid66 (2SP, southern
//! cone, Australian National), and JAD69 / Jamaica National Grid (1SP,
//! Clarke 1866). Four of Vicgrid66's printed intermediates disagree with
//! an exact 250-bit recomputation of the note's own formulas by up to
//! 1.8 mm (the note prints F -2.0145905003, tF 1.997618776,
//! rF -8472661.322, and r -8389432.783, where the exact flow gives
//! -2.0145904998, 1.9976187755, -8472661.3202, and -8389432.7821); the
//! final grid values agree either way, and the assertions here hold the
//! engine to the printed finals and, for the radius, to the exact
//! recomputation.

// The expectations compute tolerances and conversions with the standard
// library's functions on purpose, so agreement with the engine's own
// arithmetic is evidence rather than a tautology.
#![allow(clippy::disallowed_methods)]

use geodesia::catalog::core as cat;
use geodesia::point::Coord2;
use geodesia::{
    Axis, AxisDirection, CartesianCs, ConversionParameter, ConversionRecord, Crs, EllipsoidalCs,
    LambertConicParams, Method, ObjectId, Pipeline, PipelineConstructionError, ProjectionDirection,
    Step, TransformError, TransformOptions,
};

fn ok<T, E: core::fmt::Debug>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("construction must succeed: {error:?}"),
    }
}

fn local_id(code: &str) -> ObjectId {
    let authority = ok(geodesia::Authority::custom("GEODESIA-TEST"));
    ObjectId::new(authority, ok(geodesia::Code::text(code)))
}

fn dms(degrees: f64, minutes: f64, seconds: f64) -> f64 {
    let magnitude = degrees.abs() + minutes / 60.0 + seconds / 3600.0;
    if degrees.is_sign_negative() {
        -magnitude
    } else {
        magnitude
    }
}

/// The US survey foot in meters, the exact defining ratio.
const FTUS_M: f64 = 1200.0 / 3937.0;

fn lon_lat_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, cat::degree().clone()),
        Axis::new(AxisDirection::North, cat::degree().clone()),
    ]
}

fn east_north_meters() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::East, cat::meter().clone()),
        Axis::new(AxisDirection::North, cat::meter().clone()),
    ]
}

// ===========================================================================
// Ellipsoids of the worked examples and the characterized edge
// ===========================================================================

/// Clarke 1866, by a and b exactly as both Clarke 1866 examples state it.
fn clarke_1866() -> geodesia::Ellipsoid {
    ok(geodesia::Ellipsoid::from_semi_minor(
        local_id("clarke-1866"),
        6_378_206.4,
        6_356_583.8,
    ))
}

/// Australian National Spheroid, a and 1/f as the Vicgrid66 example
/// states it.
fn australian_national() -> geodesia::Ellipsoid {
    ok(geodesia::Ellipsoid::from_inverse_flattening(
        local_id("australian-national"),
        6_378_160.0,
        298.25,
    ))
}

/// The ellipsoid whose derived first eccentricity is exactly 0.12 in
/// f64, the shared characterized edge (the Mercator variant A suite pins
/// the flattening).
fn endpoint_ellipsoid() -> geodesia::Ellipsoid {
    ok(geodesia::Ellipsoid::from_flattening(
        local_id("endpoint"),
        6_377_397.155,
        0.007_226_108_320_731_471,
    ))
}

// ===========================================================================
// Pipelines
// ===========================================================================

fn geographic(code: &str, ellipsoid: &geodesia::Ellipsoid) -> Crs {
    let datum = ok(geodesia::GeodeticDatum::new(
        local_id("datum"),
        ellipsoid.clone(),
        cat::greenwich().clone(),
    )
    .build());
    ok(Crs::geographic(
        local_id(code),
        datum,
        ok(EllipsoidalCs::new(lon_lat_axes())),
    )
    .build())
}

fn projected(code: &str, ellipsoid: &geodesia::Ellipsoid, conversion: ConversionRecord) -> Crs {
    let datum = ok(geodesia::GeodeticDatum::new(
        local_id("datum"),
        ellipsoid.clone(),
        cat::greenwich().clone(),
    )
    .build());
    let base = geodesia::GeographicBase::new(
        local_id("base"),
        datum,
        ok(EllipsoidalCs::new(lon_lat_axes())),
    );
    ok(Crs::projected(
        local_id(code),
        base,
        conversion,
        ok(CartesianCs::new(east_north_meters())),
    )
    .build())
}

/// A one-step pipeline around the method, forward (geographic in) or
/// reverse (projected in) per the parameters' direction.
fn method_pipeline(method: Method, ellipsoid: &geodesia::Ellipsoid, forward: bool) -> Pipeline {
    let record = ConversionRecord::new(ObjectId::epsg(9802), vec![]);
    let geographic = geographic("geographic", ellipsoid);
    let projected = projected("projected", ellipsoid, record);
    let axes = if forward {
        lon_lat_axes()
    } else {
        east_north_meters()
    };
    let step = ok(Step::new(method, axes, None));
    if forward {
        ok(Pipeline::builder(&geographic, &projected)
            .step(step)
            .build())
    } else {
        ok(Pipeline::builder(&projected, &geographic)
            .step(step)
            .build())
    }
}

fn one(pipeline: &Pipeline, point: [f64; 2]) -> geodesia::PointOutcome<Coord2> {
    let batch = pipeline.transform_2d(
        &[Coord2 {
            x: point[0],
            y: point[1],
        }],
        &TransformOptions::new(),
    );
    ok(batch).into_outcomes().remove(0)
}

fn transformed(pipeline: &Pipeline, point: [f64; 2]) -> [f64; 2] {
    match one(pipeline, point).transformed() {
        Some(result) => [result.x, result.y],
        None => panic!("the point must transform"),
    }
}

fn refusal(pipeline: &Pipeline, point: [f64; 2]) -> TransformError {
    let outcome = one(pipeline, point);
    match outcome.failure() {
        Some(error) => error.clone(),
        None => panic!("the point must refuse; it transformed"),
    }
}

// ===========================================================================
// The worked examples' parameters
// ===========================================================================

fn texas_params(direction: ProjectionDirection) -> LambertConicParams {
    ok(LambertConicParams::two_standard_parallels(
        direction,
        &clarke_1866(),
        dms(27.0, 50.0, 0.0),
        -99.0,
        dms(28.0, 23.0, 0.0),
        dms(30.0, 17.0, 0.0),
        2_000_000.0 * FTUS_M,
        0.0,
    ))
}

fn vicgrid_params(direction: ProjectionDirection) -> LambertConicParams {
    ok(LambertConicParams::two_standard_parallels(
        direction,
        &australian_national(),
        -37.0,
        145.0,
        -36.0,
        -38.0,
        2_500_000.0,
        4_500_000.0,
    ))
}

fn jamaica_params(direction: ProjectionDirection) -> LambertConicParams {
    ok(LambertConicParams::one_standard_parallel(
        direction,
        &clarke_1866(),
        18.0,
        -77.0,
        1.0,
        250_000.0,
        150_000.0,
    ))
}

/// The Texas example's 9802 record, every parameter by its registry name
/// and unit; the grid parameters in meters (the registry's ftUS grid is
/// composed through unit steps outside the kernel, and the example's
/// values convert by the exact defining ratio).
fn texas_record() -> ConversionRecord {
    ConversionRecord::new(
        ObjectId::epsg(9802),
        vec![
            ok(ConversionParameter::new(
                "Latitude of false origin",
                dms(27.0, 50.0, 0.0),
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Longitude of false origin",
                -99.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Latitude of 1st standard parallel",
                dms(28.0, 23.0, 0.0),
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Latitude of 2nd standard parallel",
                dms(30.0, 17.0, 0.0),
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Easting at false origin",
                2_000_000.0 * FTUS_M,
                cat::meter().clone(),
            )),
            ok(ConversionParameter::new(
                "Northing at false origin",
                0.0,
                cat::meter().clone(),
            )),
        ],
    )
}

fn jamaica_record() -> ConversionRecord {
    ConversionRecord::new(
        ObjectId::epsg(9801),
        vec![
            ok(ConversionParameter::new(
                "Latitude of natural origin",
                18.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Longitude of natural origin",
                -77.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Scale factor at natural origin",
                1.0,
                cat::unity().clone(),
            )),
            ok(ConversionParameter::new(
                "False easting",
                250_000.0,
                cat::meter().clone(),
            )),
            ok(ConversionParameter::new(
                "False northing",
                150_000.0,
                cat::meter().clone(),
            )),
        ],
    )
}

fn record_pipeline(record: &ConversionRecord, ellipsoid: &geodesia::Ellipsoid) -> Pipeline {
    let geographic = geographic("geographic", ellipsoid);
    let projected = projected("projected", ellipsoid, record.clone());
    let step = ok(Step::from_record(
        record,
        geodesia::AccuracySource::CallerSupplied,
        Some(ellipsoid),
        lon_lat_axes(),
        &east_north_meters(),
        None,
    ));
    ok(Pipeline::builder(&geographic, &projected)
        .step(step)
        .build())
}

// ===========================================================================
// The worked examples
// ===========================================================================

#[test]
fn lambert_conic_texas_example_reproduces_the_printed_grid() {
    // GN 7-2 Example 1 (northern hemisphere), through the record
    // boundary, so the registry parameter names are load-bearing here.
    // 28 30 00 N, 96 00 00 W to E 2963503.91, N 254759.80 US survey
    // feet, printed to 0.01 ftUS.
    let pipeline = record_pipeline(&texas_record(), &clarke_1866());
    let result = transformed(&pipeline, [-96.0, 28.5]);
    assert!(
        (result[0] / FTUS_M - 2_963_503.91).abs() <= 5.0e-3,
        "easting {} ftUS",
        result[0] / FTUS_M
    );
    assert!(
        (result[1] / FTUS_M - 254_759.80).abs() <= 5.0e-3,
        "northing {} ftUS",
        result[1] / FTUS_M
    );
    // The reverse recovers the input to the example's printed precision
    // (0.001 arc second).
    let reverse = method_pipeline(
        Method::LambertConicConformal2Sp(texas_params(ProjectionDirection::ProjectedToGeographic)),
        &clarke_1866(),
        false,
    );
    let back = transformed(&reverse, result);
    assert!((back[0] - -96.0).abs() <= 1.0e-7, "longitude {}", back[0]);
    assert!((back[1] - 28.5).abs() <= 1.0e-7, "latitude {}", back[1]);
}

#[test]
fn lambert_conic_vicgrid_example_reproduces_with_the_southern_sign() {
    // GN 7-2 Example 2 (southern hemisphere): the cone constant and the
    // radii are negative, and the reverse negates both atan2 arguments.
    // 37 45 00 S, 144 45 00 E to E 2477968.963, N 4416742.535 m,
    // printed to the millimeter.
    let forward = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::GeographicToProjected,
        )),
        &australian_national(),
        true,
    );
    let result = transformed(&forward, [dms(144.0, 45.0, 0.0), dms(-37.0, 45.0, 0.0)]);
    assert!(
        (result[0] - 2_477_968.963).abs() <= 1.0e-3,
        "easting {}",
        result[0]
    );
    assert!(
        (result[1] - 4_416_742.535).abs() <= 1.0e-3,
        "northing {}",
        result[1]
    );
    let reverse = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::ProjectedToGeographic,
        )),
        &australian_national(),
        false,
    );
    let back = transformed(&reverse, result);
    assert!((back[0] - 144.75).abs() <= 1.0e-7, "longitude {}", back[0]);
    assert!((back[1] - -37.75).abs() <= 1.0e-7, "latitude {}", back[1]);
}

#[test]
fn lambert_conic_jamaica_example_reproduces_the_1sp_grid() {
    // GN 7-2's 1SP example, through the record boundary. 17 55 55.80 N,
    // 76 56 37.26 W to E 255966.58, N 142493.51 m, printed to 0.01 m.
    let pipeline = record_pipeline(&jamaica_record(), &clarke_1866());
    let input = [dms(-76.0, 56.0, 37.26), dms(17.0, 55.0, 55.80)];
    let result = transformed(&pipeline, input);
    assert!(
        (result[0] - 255_966.58).abs() <= 5.0e-3,
        "easting {}",
        result[0]
    );
    assert!(
        (result[1] - 142_493.51).abs() <= 5.0e-3,
        "northing {}",
        result[1]
    );
    let reverse = method_pipeline(
        Method::LambertConicConformal1Sp(jamaica_params(
            ProjectionDirection::ProjectedToGeographic,
        )),
        &clarke_1866(),
        false,
    );
    let back = transformed(&reverse, result);
    assert!(
        (back[0] - input[0]).abs() <= 1.0e-7,
        "longitude {}",
        back[0]
    );
    assert!((back[1] - input[1]).abs() <= 1.0e-7, "latitude {}", back[1]);
}

// ===========================================================================
// Identity and accuracy
// ===========================================================================

#[test]
fn lambert_conic_identities_and_accuracy_are_the_registry_facts() {
    let two = ok(Step::new(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::GeographicToProjected,
        )),
        lon_lat_axes(),
        None,
    ));
    assert_eq!(*two.method_id(), ObjectId::epsg(9802));
    assert_eq!(two.method_name(), "Lambert Conic Conformal (2SP)");
    let one_sp = ok(Step::new(
        Method::LambertConicConformal1Sp(jamaica_params(
            ProjectionDirection::GeographicToProjected,
        )),
        lon_lat_axes(),
        None,
    ));
    assert_eq!(*one_sp.method_id(), ObjectId::epsg(9801));
    assert_eq!(one_sp.method_name(), "Lambert Conic Conformal (1SP)");
    // Definitionally exact, and no fitness note: the reverse is the
    // exact fixed point at a proven count, not a truncated series.
    for step in [&two, &one_sp] {
        assert_eq!(step.accuracy().status().to_string(), "definitionally exact");
        assert!(
            step.accuracy().fitness().is_empty(),
            "no fitness note belongs on this method"
        );
    }
}

// ===========================================================================
// Degenerate definitions
// ===========================================================================

#[test]
fn lambert_conic_equal_parallels_refuse_with_the_1sp_pointer() {
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        -37.0,
        145.0,
        -36.5,
        -36.5,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("equal standard parallels must refuse");
    };
    assert_eq!(
        error.to_string(),
        "the standard parallels of EPSG:9802 are equal (-36.5 degrees); the two-parallel \
         definition is undefined there, and a cone tangent at one parallel is Lambert Conic \
         Conformal (1SP), EPSG:9801"
    );
}

#[test]
fn lambert_conic_cylinder_definitions_refuse() {
    // Antisymmetric parallels make the 2SP cone constant exactly zero.
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        0.0,
        145.0,
        -30.0,
        30.0,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("an antisymmetric pair must refuse");
    };
    assert_eq!(
        error.to_string(),
        "invalid parameter for Latitude of 2nd standard parallel: the cone degenerates to a \
         cylinder (n = 0), where the conic formulas are not defined"
    );
    // The 1SP origin on the equator is the same cylinder.
    let result = LambertConicParams::one_standard_parallel(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        0.0,
        145.0,
        1.0,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("an equatorial origin must refuse");
    };
    assert_eq!(
        error.to_string(),
        "invalid parameter for Latitude of natural origin: the cone degenerates to a cylinder \
         (n = 0), where the conic formulas are not defined"
    );
}

#[test]
fn lambert_conic_pole_parallels_and_far_pole_origin_refuse() {
    // A parallel at a pole flattens the cone into a plane, and it wins
    // over the equal-parallels refusal, whose message recommends 1SP
    // (itself refused at a pole).
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        0.0,
        145.0,
        90.0,
        90.0,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("a polar parallel must refuse");
    };
    assert_eq!(
        error.to_string(),
        "invalid parameter for Latitude of 1st standard parallel: a standard parallel at a pole \
         flattens the cone into a plane, where the conic formulas are not defined"
    );
    let result = LambertConicParams::one_standard_parallel(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        -90.0,
        145.0,
        1.0,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("a polar origin must refuse");
    };
    assert_eq!(
        error.to_string(),
        "invalid parameter for Latitude of natural origin: a standard parallel at a pole \
         flattens the cone into a plane, where the conic formulas are not defined"
    );
    // The false origin at the far pole: a southern cone's apex is the
    // south pole, so the north pole is beyond it.
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        90.0,
        145.0,
        -36.0,
        -38.0,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("the far-pole origin must refuse");
    };
    assert_eq!(
        error.to_string(),
        "invalid parameter for Latitude of false origin: the false origin lies at the pole \
         beyond the cone's apex, where the projection is not defined"
    );
}

#[test]
fn lambert_conic_latitude_parameters_carry_their_own_sentences() {
    let ellipsoid = australian_national();
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &ellipsoid,
        91.0,
        145.0,
        -36.0,
        -38.0,
        0.0,
        0.0,
    );
    assert_eq!(
        ok_err(result).to_string(),
        "invalid parameter for Latitude of false origin: the latitude of false origin must lie \
         between -90 and 90 degrees inclusive"
    );
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &ellipsoid,
        -37.0,
        145.0,
        f64::NAN,
        -38.0,
        0.0,
        0.0,
    );
    assert_eq!(
        ok_err(result).to_string(),
        "invalid parameter for Latitude of 1st standard parallel: a standard parallel must lie \
         between -90 and 90 degrees inclusive"
    );
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &ellipsoid,
        -37.0,
        145.0,
        -36.0,
        -90.5,
        0.0,
        0.0,
    );
    assert_eq!(
        ok_err(result).to_string(),
        "invalid parameter for Latitude of 2nd standard parallel: a standard parallel must lie \
         between -90 and 90 degrees inclusive"
    );
    let result = LambertConicParams::one_standard_parallel(
        ProjectionDirection::GeographicToProjected,
        &ellipsoid,
        -90.5,
        145.0,
        1.0,
        0.0,
        0.0,
    );
    assert_eq!(
        ok_err(result).to_string(),
        "invalid parameter for Latitude of natural origin: the latitude of natural origin must \
         lie between -90 and 90 degrees inclusive"
    );
}

#[test]
fn lambert_conic_finite_and_scale_rules_hold_verbatim() {
    let ellipsoid = australian_national();
    let result = LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &ellipsoid,
        -37.0,
        f64::INFINITY,
        -36.0,
        -38.0,
        0.0,
        0.0,
    );
    assert_eq!(
        ok_err(result).to_string(),
        "invalid parameter for Lambert Conic Conformal (2SP): every parameter must be finite"
    );
    let result = LambertConicParams::one_standard_parallel(
        ProjectionDirection::GeographicToProjected,
        &ellipsoid,
        18.0,
        -77.0,
        0.0,
        0.0,
        0.0,
    );
    assert_eq!(
        ok_err(result).to_string(),
        "invalid parameter for Scale factor at natural origin: the scale factor must be a \
         positive finite number"
    );
    let result = LambertConicParams::one_standard_parallel(
        ProjectionDirection::GeographicToProjected,
        &ellipsoid,
        18.0,
        -77.0,
        1.0,
        f64::NAN,
        0.0,
    );
    assert_eq!(
        ok_err(result).to_string(),
        "invalid parameter for Lambert Conic Conformal (1SP): every parameter must be finite"
    );
}

fn ok_err<T>(result: Result<T, PipelineConstructionError>) -> PipelineConstructionError {
    match result {
        Ok(_) => panic!("the construction must refuse"),
        Err(error) => error,
    }
}

#[test]
fn lambert_conic_eccentricity_beyond_the_characterized_range_refuses() {
    // The shared edge (the Mercator variant A suite pins the comparison
    // at the representable boundary); here the claim is that both
    // layouts refuse beyond it with their own method identity, and that
    // the boundary itself builds.
    let refused = ok(geodesia::Ellipsoid::from_flattening(
        local_id("beyond-range"),
        6_377_397.155,
        0.008_486_006_150_190_573,
    ));
    let f = refused.flattening();
    let eccentricity = (f * (2.0 - f)).sqrt();
    for (error, method) in [
        (
            ok_err(LambertConicParams::two_standard_parallels(
                ProjectionDirection::GeographicToProjected,
                &refused,
                -37.0,
                145.0,
                -36.0,
                -38.0,
                0.0,
                0.0,
            )),
            "EPSG:9802",
        ),
        (
            ok_err(LambertConicParams::one_standard_parallel(
                ProjectionDirection::GeographicToProjected,
                &refused,
                18.0,
                -77.0,
                1.0,
                0.0,
                0.0,
            )),
            "EPSG:9801",
        ),
    ] {
        assert_eq!(
            error.to_string(),
            format!(
                "outside the characterized range of {method}: eccentricity {eccentricity} \
                 exceeds 0.12; the defining series' truncation is characterized only up to \
                 that value"
            ),
        );
    }
    assert!(
        LambertConicParams::two_standard_parallels(
            ProjectionDirection::GeographicToProjected,
            &endpoint_ellipsoid(),
            -37.0,
            145.0,
            -36.0,
            -38.0,
            0.0,
            0.0,
        )
        .is_ok(),
        "the boundary itself is inside the characterized range"
    );
}

// ===========================================================================
// The poles and the cone's image
// ===========================================================================

#[test]
fn lambert_conic_apex_pole_forward_is_the_explicit_value() {
    // Southern cone: the apex is the south pole, at (E_R, N_R + r_R) on
    // the grid, whatever the longitude. The probe's false easting is
    // negative zero, so the assertion is on bits: the explicit branch
    // returns the stored easting unchanged, where an additive flow
    // would launder -0.0 into +0.0. The probe longitude sits east of
    // the central meridian, where the additive flow's zero product
    // carries the positive sign; west of it the product's own sign
    // masks the laundering.
    let params = ok(LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        -37.0,
        145.0,
        -36.0,
        -38.0,
        -0.0,
        4_500_000.0,
    ));
    let forward = method_pipeline(
        Method::LambertConicConformal2Sp(params),
        &australian_national(),
        true,
    );
    let at_apex = transformed(&forward, [-100.0, -90.0]);
    assert_eq!(
        at_apex[0].to_bits(),
        (-0.0_f64).to_bits(),
        "the apex easting is the false easting, bit for bit"
    );
    // N_R + r_R with the exact 250-bit radius -8472661.32021...; the
    // printed note value is -8472661.322 (module documentation).
    assert!(
        (at_apex[1] - (4_500_000.0 - 8_472_661.320_2)).abs() <= 1.0e-3,
        "the apex northing sits r_R above the false origin: {}",
        at_apex[1]
    );
    // An apex origin: the false origin is the apex itself.
    let apex_origin = ok(LambertConicParams::two_standard_parallels(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        -90.0,
        145.0,
        -36.0,
        -38.0,
        2_500_000.0,
        4_500_000.0,
    ));
    let forward = method_pipeline(
        Method::LambertConicConformal2Sp(apex_origin),
        &australian_national(),
        true,
    );
    let at_apex = transformed(&forward, [0.0, -90.0]);
    // The apex origin's image is the false origin itself, exactly.
    assert_eq!(at_apex[0].to_bits(), 2_500_000.0_f64.to_bits());
    assert_eq!(at_apex[1].to_bits(), 4_500_000.0_f64.to_bits());
}

#[test]
fn lambert_conic_far_pole_and_beyond_poles_refuse() {
    let forward = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::GeographicToProjected,
        )),
        &australian_national(),
        true,
    );
    // The far pole of the southern cone is the north pole (W5).
    let error = refusal(&forward, [145.0, 90.0]);
    assert_eq!(
        error.to_string(),
        "outside the domain of EPSG:9802: the pole beyond the cone's apex is not on the \
         projection"
    );
    // Beyond either pole is not a latitude (W7).
    let error = refusal(&forward, [145.0, -90.000_000_001]);
    assert_eq!(
        error.to_string(),
        "outside the domain of EPSG:9802: a value beyond the poles is not a latitude; \
         latitudes must lie between -90 and 90 degrees inclusive"
    );
    // A northern 1SP cone's far pole is the south pole.
    let forward = method_pipeline(
        Method::LambertConicConformal1Sp(jamaica_params(
            ProjectionDirection::GeographicToProjected,
        )),
        &clarke_1866(),
        true,
    );
    let error = refusal(&forward, [-77.0, -90.0]);
    assert_eq!(
        error.to_string(),
        "outside the domain of EPSG:9801: the pole beyond the cone's apex is not on the \
         projection"
    );
}

#[test]
fn lambert_conic_reverse_apex_and_outside_image() {
    // The southern apex, exactly: E_R and N_R + r_R on the grid. The
    // explicit branch returns the apex pole with the reference
    // longitude; without it the recovered angle would be atan2 of two
    // negated zeros, half a turn off, outside the cone's image.
    let reverse = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::ProjectedToGeographic,
        )),
        &australian_national(),
        false,
    );
    let forward = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::GeographicToProjected,
        )),
        &australian_national(),
        true,
    );
    let apex = transformed(&forward, [145.0, -90.0]);
    let at_apex = transformed(&reverse, apex);
    // The documented convention, exactly: the reference longitude and
    // the apex pole.
    assert_eq!(at_apex[0].to_bits(), 145.0_f64.to_bits());
    assert_eq!(at_apex[1].to_bits(), (-90.0_f64).to_bits());
    // Outside the image (W6): the southern cone spans |theta| <=
    // pi |n| (about 108 degrees of theta), so a grid point whose angle
    // from the central meridian exceeds it has no longitude on the
    // cone. A point on the far side of the apex is the clean probe.
    let error = refusal(&reverse, [2_500_000.0, 4_500_000.0 - 2.0 * 8_472_661.32]);
    assert_eq!(
        error.to_string(),
        "outside the domain of EPSG:9802: the point lies outside the image of the cone (its \
         angle from the central meridian exceeds the cone's span)"
    );
}

// ===========================================================================
// Round trips and the longitude wrap
// ===========================================================================

#[test]
fn lambert_conic_round_trips_hold_across_the_cone() {
    // Forward then reverse within 2e-9 degree (about 0.2 mm of ground),
    // from near the apex to deep in the far hemisphere of latitudes and
    // out to the antimeridian, on the southern 2SP cone and the
    // northern 1SP cone.
    let southern_forward = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::GeographicToProjected,
        )),
        &australian_national(),
        true,
    );
    let southern_reverse = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::ProjectedToGeographic,
        )),
        &australian_national(),
        false,
    );
    let northern_forward = method_pipeline(
        Method::LambertConicConformal1Sp(jamaica_params(
            ProjectionDirection::GeographicToProjected,
        )),
        &clarke_1866(),
        true,
    );
    let northern_reverse = method_pipeline(
        Method::LambertConicConformal1Sp(jamaica_params(
            ProjectionDirection::ProjectedToGeographic,
        )),
        &clarke_1866(),
        false,
    );
    let latitudes: [f64; 9] = [-89.9, -75.0, -38.0, -37.0, -5.0, 0.0, 18.0, 45.0, 89.0];
    // The exact antimeridian offset sits on the cone's boundary ray,
    // where the reverse may refuse loudly within ulps (the image test
    // covers it); the sweep stays just inside.
    let longitude_offsets = [-179.0, -90.0, -1.0, 0.0, 0.5, 30.0, 179.5];
    for (forward, reverse, center, southern) in [
        (&southern_forward, &southern_reverse, 145.0, true),
        (&northern_forward, &northern_reverse, -77.0, false),
    ] {
        for lat in latitudes {
            // The far hemisphere's deepest sample stays off each cone:
            // the far pole is off the projection, and the apex pole has
            // its own explicit test. The index comparison keeps the
            // sweep's floats out of equality tests.
            let deepest: f64 = if southern { -89.9 } else { 89.0 };
            if lat.to_bits() == deepest.to_bits() {
                continue;
            }
            for offset in longitude_offsets {
                let lon = center + offset;
                let out = transformed(forward, [lon, lat]);
                let back = transformed(reverse, out);
                // The reverse names longitudes in (-180, 180], so the
                // comparison reduces the input the same way (the
                // antimeridian itself keeps +180).
                let expected = -((-lon + 540.0).rem_euclid(360.0) - 180.0);
                assert!(
                    (back[0] - expected).abs() <= 2.0e-9,
                    "longitude round trip at ({lon}, {lat}): {} against {expected}",
                    back[0]
                );
                assert!(
                    (back[1] - lat).abs() <= 2.0e-9,
                    "latitude round trip at ({lon}, {lat}): {}",
                    back[1]
                );
            }
        }
    }
}

#[test]
fn lambert_conic_longitude_wraps_onto_the_circle() {
    // A point 200 degrees east of the central meridian is 160 degrees
    // west of it: the forward reduces the difference onto the circle,
    // so both longitudes land on the same grid point, and the reverse
    // names the reduced longitude.
    let forward = method_pipeline(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::GeographicToProjected,
        )),
        &australian_national(),
        true,
    );
    let direct = transformed(&forward, [145.0 - 160.0, -37.75]);
    let wrapped = transformed(&forward, [145.0 + 200.0, -37.75]);
    assert_eq!(
        [direct[0].to_bits(), direct[1].to_bits()],
        [wrapped[0].to_bits(), wrapped[1].to_bits()],
        "one meridian, one grid point"
    );
}

// ===========================================================================
// Stored-value probes: the evaluation forms and the iteration count
// ===========================================================================

#[test]
fn lambert_conic_near_cylinder_northing_matches_the_stored_value() {
    // A 1SP cone one hundred-thousandth of a degree from the equator
    // (n about 1.7e-7) on Australian National, the point 5 degrees from
    // the origin and 3 from the central meridian. The engine's northing
    // sits within one ulp of the 250-bit evaluation of the note's
    // literal statement (the reference suite carries the sweep); the
    // literal f64 northing errs by 4.1 mm here, so the stored bits pin
    // the expm1 evaluation form.
    let params = ok(LambertConicParams::one_standard_parallel(
        ProjectionDirection::GeographicToProjected,
        &australian_national(),
        1.0e-5,
        0.0,
        1.0,
        0.0,
        0.0,
    ));
    let forward = method_pipeline(
        Method::LambertConicConformal1Sp(params),
        &australian_national(),
        true,
    );
    let result = transformed(&forward, [3.0, 5.0]);
    assert_eq!(result[0].to_bits(), 0x4114_621E_AFB7_6674, "easting bits");
    assert_eq!(result[1].to_bits(), 0x4120_E4E1_4A13_A5A2, "northing bits");
}

#[test]
fn lambert_conic_endpoint_reverse_matches_the_stored_values() {
    // The characterized edge (e exactly 0.12), a 1SP cone at 45
    // degrees. Two stored reverses pin the iteration at its proven
    // count: near the equator (the recovered isometric latitude about
    // 2.7e-7) the ninth evaluation still moves the last bit, so a count
    // one short fails here; at 80 degrees the count is long converged.
    // Both stored values sit within one ulp of the 250-bit reference.
    let forward = method_pipeline(
        Method::LambertConicConformal1Sp(ok(LambertConicParams::one_standard_parallel(
            ProjectionDirection::GeographicToProjected,
            &endpoint_ellipsoid(),
            45.0,
            0.0,
            1.0,
            0.0,
            0.0,
        ))),
        &endpoint_ellipsoid(),
        true,
    );
    let reverse = method_pipeline(
        Method::LambertConicConformal1Sp(ok(LambertConicParams::one_standard_parallel(
            ProjectionDirection::ProjectedToGeographic,
            &endpoint_ellipsoid(),
            45.0,
            0.0,
            1.0,
            0.0,
            0.0,
        ))),
        &endpoint_ellipsoid(),
        false,
    );
    let near_equator = transformed(&forward, [2.0, 1.53e-5]);
    assert_eq!(near_equator[0].to_bits(), 0x4111_D9EE_43EA_3AC0);
    assert_eq!(near_equator[1].to_bits(), 0xC154_C6E2_286A_1390);
    let back = transformed(&reverse, near_equator);
    assert_eq!(back[0].to_bits(), 2.0_f64.to_bits(), "longitude bits");
    assert_eq!(back[1].to_bits(), 0x3EF0_0B0F_FE84_C633, "latitude bits");
    let high = transformed(&forward, [3.0, 80.0]);
    assert_eq!(high[0].to_bits(), 0x40F3_51B4_4E28_25E6);
    assert_eq!(high[1].to_bits(), 0x4150_4438_8052_A774);
    let back = transformed(&reverse, high);
    assert_eq!(back[0].to_bits(), 3.0_f64.to_bits(), "longitude bits");
    assert_eq!(back[1].to_bits(), 0x4054_0000_0000_0001, "latitude bits");
}

// ===========================================================================
// The record boundary
// ===========================================================================

#[test]
fn lambert_conic_record_units_and_presence_are_enforced() {
    // A 2SP record with a parallel in an angular unit other than
    // degrees is refused, never converted silently.
    let mut parameters = texas_record().parameters().to_vec();
    parameters[2] = ok(ConversionParameter::new(
        "Latitude of 1st standard parallel",
        31.537_037,
        cat::unity().clone(),
    ));
    let record = ConversionRecord::new(ObjectId::epsg(9802), parameters);
    let Err(error) = Step::from_record(
        &record,
        geodesia::AccuracySource::CallerSupplied,
        Some(&clarke_1866()),
        lon_lat_axes(),
        &east_north_meters(),
        None,
    ) else {
        panic!("a wrong unit must refuse");
    };
    assert_eq!(
        error.to_string(),
        "invalid parameter for Latitude of 1st standard parallel: this parameter must be \
         stated in degrees"
    );
    // A missing parameter names itself.
    let mut parameters = texas_record().parameters().to_vec();
    parameters.remove(5);
    let record = ConversionRecord::new(ObjectId::epsg(9802), parameters);
    let Err(error) = Step::from_record(
        &record,
        geodesia::AccuracySource::CallerSupplied,
        Some(&clarke_1866()),
        lon_lat_axes(),
        &east_north_meters(),
        None,
    ) else {
        panic!("a missing parameter must refuse");
    };
    assert_eq!(
        error.to_string(),
        "missing required parameter \"Northing at false origin\""
    );
}

#[test]
fn lambert_conic_unimplemented_variants_refuse_by_identity() {
    // The registry's other Lambert variants (1SP variant B 1102,
    // Michigan 1051, Belgium 9803, West Orientated 9826, and the
    // near-conformal 9817) reach the catalog boundary refusal, never a
    // guessed computation.
    for code in [1102_u32, 9826, 9803, 1051, 9817] {
        let record = ConversionRecord::new(ObjectId::epsg(code), vec![]);
        let Err(error) = Step::from_record(
            &record,
            geodesia::AccuracySource::CallerSupplied,
            None,
            lon_lat_axes(),
            &east_north_meters(),
            None,
        ) else {
            panic!("EPSG:{code} must refuse");
        };
        assert_eq!(
            error.to_string(),
            format!("method EPSG:{code} is not implemented by this engine version")
        );
    }
}

// ===========================================================================
// Inversion
// ===========================================================================

#[test]
fn lambert_conic_inverts_through_the_step() {
    // A step's exact inverse swaps the declared direction; forward then
    // the inverted step recovers the input within the round-trip
    // tolerance, on both layouts.
    let forward_step = ok(Step::new(
        Method::LambertConicConformal2Sp(vicgrid_params(
            ProjectionDirection::GeographicToProjected,
        )),
        lon_lat_axes(),
        None,
    ));
    let geographic = geographic("geographic", &australian_national());
    let projected = projected(
        "projected",
        &australian_national(),
        ConversionRecord::new(ObjectId::epsg(9802), vec![]),
    );
    let there = ok(Pipeline::builder(&geographic, &projected)
        .step(forward_step)
        .build());
    let and_back = ok(there.inverse());
    let out = transformed(&there, [144.75, -37.75]);
    let back = transformed(&and_back, out);
    assert!((back[0] - 144.75).abs() <= 2.0e-9);
    assert!((back[1] - -37.75).abs() <= 2.0e-9);
}
