// tests/methods/mercator.rs

//! The Mercator projections, variant A (EPSG:9804) and the Popular
//! Visualisation Pseudo Mercator (EPSG:1024): the Guidance Note 7-2
//! worked examples, the pole refusal, round trips, and the fitness notes.
//!
//! Variant A's example is Makassar / NEIEZ (Bessel 1841, natural origin
//! 110 E, scale 0.997, FE 3900000, FN 900000), where 3 S 120 E maps to
//! 5009726.58 E, 569150.82 N. The Pseudo Mercator example maps
//! 24 22 54.433 N, 100 20 00 W to -11169055.58 E, 2800000.00 N, and the
//! reverse at 2810000.00 N gives 0.426970023 rad.

// The expectations recompute intermediates with the standard library's
// functions on purpose, so agreement with the engine's own arithmetic is
// evidence rather than a tautology.
#![allow(clippy::disallowed_methods)]

use geodesia::catalog::core as cat;
use geodesia::point::Coord2;
use geodesia::{
    Axis, AxisDirection, CartesianCs, ConversionParameter, ConversionRecord, Crs, CrsDefinition,
    EllipsoidalCs, MercatorAParams, Method, ObjectId, Pipeline, ProjectionDirection, Step,
    TransformError, TransformOptions, WebMercatorParams,
};

// ===========================================================================
// Registry worked-example values (from the registry's method renderings)
// ===========================================================================

/// Makassar / NEIEZ input: longitude 120 E, latitude 3 S, in degrees.
const MAKASSAR_IN: [f64; 2] = [120.0, -3.0];
/// Makassar / NEIEZ output, printed to 0.01 m.
const MAKASSAR_OUT: [f64; 2] = [5_009_726.58, 569_150.82];

/// The 1024 example input: 100 20 00.000 W, 24 22 54.433 N, exact from
/// its sexagesimal statement.
const PSEUDO_IN: [f64; 2] = [-(100.0 + 20.0 / 60.0), 24.0 + 22.0 / 60.0 + 54.433 / 3600.0];
/// The 1024 example output, printed to 0.01 m.
const PSEUDO_OUT: [f64; 2] = [-11_169_055.58, 2_800_000.00];
/// The 1024 reverse example, with the same easting 10 km further north
/// and its published latitude in radians.
const PSEUDO_REVERSE_N: f64 = 2_810_000.00;
const PSEUDO_REVERSE_LAT_RAD: f64 = 0.426_970_023;

fn ok<T, E: core::fmt::Debug>(result: Result<T, E>) -> T {
    match result {
        Ok(value) => value,
        Err(error) => panic!("construction must succeed: {error:?}"),
    }
}

// ===========================================================================
// Test world
// ===========================================================================

fn local_id(code: &str) -> ObjectId {
    let authority = ok(geodesia::Authority::custom("GEODESIA-TEST"));
    ObjectId::new(authority, ok(geodesia::Code::text(code)))
}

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

/// A Bessel 1841 datum for the Makassar example world.
fn bessel_datum() -> geodesia::GeodeticDatum {
    let ellipsoid = ok(geodesia::Ellipsoid::from_inverse_flattening(
        local_id("bessel-1841"),
        6_377_397.155,
        299.152_812_8,
    ));
    ok(geodesia::GeodeticDatum::new(
        local_id("makassar-datum"),
        ellipsoid,
        cat::greenwich().clone(),
    )
    .build())
}

/// Longitude-latitude geographic CRS over the given datum.
fn geographic_lon_lat(code: &str, datum: geodesia::GeodeticDatum) -> Crs {
    let cs = ok(EllipsoidalCs::new(lon_lat_axes()));
    ok(Crs::geographic(local_id(code), datum, cs).build())
}

/// A projected CRS over the given datum, carrying the given conversion.
fn projected(code: &str, datum: geodesia::GeodeticDatum, conversion: ConversionRecord) -> Crs {
    let base = geodesia::GeographicBase::new(
        local_id("base"),
        datum,
        ok(EllipsoidalCs::new(lon_lat_axes())),
    );
    let cs = ok(CartesianCs::new(east_north_meters()));
    ok(Crs::projected(local_id(code), base, conversion, cs).build())
}

fn makassar_record() -> ConversionRecord {
    ConversionRecord::new(
        ObjectId::epsg(9804),
        vec![
            ok(ConversionParameter::new(
                "Latitude of natural origin",
                0.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Longitude of natural origin",
                110.0,
                cat::degree().clone(),
            )),
            ok(ConversionParameter::new(
                "Scale factor at natural origin",
                0.997,
                cat::unity().clone(),
            )),
            ok(ConversionParameter::new(
                "False easting",
                3_900_000.0,
                cat::meter().clone(),
            )),
            ok(ConversionParameter::new(
                "False northing",
                900_000.0,
                cat::meter().clone(),
            )),
        ],
    )
}

fn makassar_params(direction: ProjectionDirection) -> MercatorAParams {
    let datum = bessel_datum();
    ok(MercatorAParams::new(
        direction,
        datum.ellipsoid(),
        0.0,
        110.0,
        0.997,
        3_900_000.0,
        900_000.0,
    ))
}

/// The forward Makassar pipeline, from lon-lat degrees over Bessel to
/// the projected grid.
fn makassar_forward() -> Pipeline {
    let datum = bessel_datum();
    let source = geographic_lon_lat("makassar-geographic", datum.clone());
    let target = projected("makassar-projected", datum, makassar_record());
    let step = ok(Step::new(
        Method::MercatorVariantA(makassar_params(ProjectionDirection::GeographicToProjected)),
        lon_lat_axes(),
        None,
    ));
    ok(Pipeline::builder(&source, &target).step(step).build())
}

/// The forward 1024 pipeline over the catalog's own 3857 world:
/// EPSG:4326 (latitude first) through the axis swap and the projection.
fn pseudo_mercator_4326_to_3857() -> Pipeline {
    let swap = ok(Step::new(
        Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
        vec![
            Axis::new(AxisDirection::North, cat::degree().clone()),
            Axis::new(AxisDirection::East, cat::degree().clone()),
        ],
        None,
    ));
    let CrsDefinition::Projected { conversion, .. } = cat::wgs84_pseudo_mercator().definition()
    else {
        panic!("EPSG:3857 must be projected");
    };
    let projection = ok(Step::from_record(
        conversion,
        geodesia::AccuracySource::CoreCatalog(ObjectId::epsg(3857)),
        Some(cat::wgs84_ellipsoid()),
        lon_lat_axes(),
        &east_north_meters(),
        None,
    ));
    ok(
        Pipeline::builder(cat::wgs84_geographic_2d(), cat::wgs84_pseudo_mercator())
            .step(swap)
            .step(projection)
            .build(),
    )
}

fn one(pipeline: &Pipeline, point: [f64; 2]) -> geodesia::PointOutcome<Coord2> {
    let batch = pipeline.transform_2d(
        &[Coord2 {
            x: point[0],
            y: point[1],
        }],
        &TransformOptions::new(),
    );
    let mut outcomes = ok(batch).into_outcomes();
    outcomes.remove(0)
}

fn transformed(pipeline: &Pipeline, point: [f64; 2]) -> [f64; 2] {
    match one(pipeline, point).transformed() {
        Some(result) => [result.x, result.y],
        None => panic!("point must transform"),
    }
}

fn refused(pipeline: &Pipeline, point: [f64; 2]) -> TransformError {
    match one(pipeline, point).failure() {
        Some(error) => error.clone(),
        None => panic!("point must refuse"),
    }
}

// ===========================================================================
// The registry worked examples
// ===========================================================================

#[test]
fn mercator_makassar_record_builds_the_same_step() {
    // A projected CRS's EPSG:9804 record builds through the record
    // boundary, and the step it builds computes the same bits as the one
    // built from the parameters directly.
    let datum = bessel_datum();
    let source = geographic_lon_lat("makassar-geographic", datum.clone());
    let target = projected("makassar-projected", datum.clone(), makassar_record());
    let CrsDefinition::Projected { conversion, .. } = target.definition() else {
        panic!("the Makassar CRS must be projected");
    };
    let step = ok(Step::from_record(
        conversion,
        geodesia::AccuracySource::CallerSupplied,
        Some(datum.ellipsoid()),
        lon_lat_axes(),
        &east_north_meters(),
        None,
    ));
    let from_record = ok(Pipeline::builder(&source, &target).step(step).build());
    let direct = transformed(&makassar_forward(), MAKASSAR_IN);
    let recorded = transformed(&from_record, MAKASSAR_IN);
    for axis in 0..2 {
        assert_eq!(
            recorded[axis].to_bits(),
            direct[axis].to_bits(),
            "axis {axis}"
        );
    }
}

#[test]
fn mercator_makassar_example_reproduces_forward() {
    // Printed to 0.01 m; the inputs are exact degrees, so print rounding
    // of the outputs is the whole bound.
    let result = transformed(&makassar_forward(), MAKASSAR_IN);
    for axis in 0..2 {
        assert!(
            (result[axis] - MAKASSAR_OUT[axis]).abs() <= 0.01,
            "axis {axis}: computed {} expected {}",
            result[axis],
            MAKASSAR_OUT[axis],
        );
    }
}

#[test]
fn mercator_makassar_example_reproduces_in_reverse() {
    // The printed grid values carry 0.005 m of rounding; at this
    // latitude that is under 1e-7 degree of either coordinate.
    let inverse = ok(makassar_forward().inverse());
    let result = transformed(&inverse, MAKASSAR_OUT);
    for axis in 0..2 {
        assert!(
            (result[axis] - MAKASSAR_IN[axis]).abs() <= 1.0e-7,
            "axis {axis}: computed {} expected {}",
            result[axis],
            MAKASSAR_IN[axis],
        );
    }
}

#[test]
fn mercator_pseudo_mercator_gn72_example_reproduces_forward() {
    // The example states its input in sexagesimal printed to 0.001
    // second (about 0.02 m of ground), which dominates the 0.005 m
    // print rounding of the outputs.
    let result = transformed(
        &pseudo_mercator_4326_to_3857(),
        [PSEUDO_IN[1], PSEUDO_IN[0]],
    );
    for axis in 0..2 {
        assert!(
            (result[axis] - PSEUDO_OUT[axis]).abs() <= 0.02,
            "axis {axis}: computed {} expected {}",
            result[axis],
            PSEUDO_OUT[axis],
        );
    }
}

#[test]
fn mercator_pseudo_mercator_gn72_example_reproduces_in_reverse() {
    // The registry's reverse case sits 10 km north of the forward point
    // and publishes its latitude in radians to 1e-9.
    let inverse = ok(pseudo_mercator_4326_to_3857().inverse());
    let result = transformed(&inverse, [PSEUDO_OUT[0], PSEUDO_REVERSE_N]);
    let expected_lat_deg = PSEUDO_REVERSE_LAT_RAD.to_degrees();
    assert!(
        (result[0] - expected_lat_deg).abs() <= 1.0e-7,
        "latitude: computed {} expected {expected_lat_deg}",
        result[0],
    );
    assert!(
        (result[1] - PSEUDO_IN[0]).abs() <= 1.0e-7,
        "longitude: computed {} expected {}",
        result[1],
        PSEUDO_IN[0],
    );
}

// ===========================================================================
// Domain honesty at the poles
// ===========================================================================

#[test]
fn mercator_pole_is_refused_by_both_methods() {
    for (pipeline, method) in [
        (makassar_forward(), "EPSG:9804"),
        (pseudo_mercator_4326_to_3857(), "EPSG:1024"),
    ] {
        // 4326 order is latitude first; the Makassar world is lon-lat.
        let poles: Vec<[f64; 2]> = if method == "EPSG:1024" {
            vec![[90.0, 12.0], [-90.0, 12.0], [91.0, 12.0]]
        } else {
            vec![[12.0, 90.0], [12.0, -90.0], [12.0, 91.0]]
        };
        for point in poles {
            let error = refused(&pipeline, point);
            let rendered = error.to_string();
            assert_eq!(
                rendered,
                format!(
                    "outside the domain of {method}: the projection is singular at the poles; \
                     latitudes must lie in the open interval between -90 and 90 degrees"
                ),
            );
        }
    }
}

#[test]
fn mercator_near_pole_latitudes_compute() {
    // The domain is open, not capped, with no tiling cutoff and no
    // 88-degree advisory bound. A latitude a tenth of a millidegree
    // from the pole computes, and its northing is correct and enormous.
    let result = transformed(&pseudo_mercator_4326_to_3857(), [89.9999, 0.0]);
    assert!(result[1].is_finite());
    assert!(result[1] > 6.0e7, "northing {} must be enormous", result[1]);
    let back = transformed(
        &ok(pseudo_mercator_4326_to_3857().inverse()),
        [result[0], result[1]],
    );
    assert!((back[0] - 89.9999).abs() <= 1.0e-9);
}

// ===========================================================================
// Round trips at the stated bounds
// ===========================================================================

/// A longitude difference on the circle. The kernels reduce longitudes
/// into (-180, 180], so a -180 input legitimately returns as 180.
fn circular_lon_difference(a: f64, b: f64) -> f64 {
    -((-(a - b) + 540.0).rem_euclid(360.0) - 180.0)
}

/// Structured samples in (lon deg, lat deg), covering the equator, both
/// signs of the antimeridian, mid-latitudes, and near-pole latitudes.
fn sample_lon_lat() -> Vec<[f64; 2]> {
    vec![
        [0.0, 0.0],
        [180.0, 0.0],
        [-180.0, -45.0],
        [2.2945, 48.8584],
        [-80.0, 35.0],
        [120.0, -3.0],
        [100.0, 89.9999],
        [-100.0, -89.9999],
    ]
}

#[test]
fn mercator_pseudo_mercator_round_trip_is_machine_tight() {
    // The spherical reverse exactly inverts the forward; 1e-9 degree is
    // about 0.1 micrometer of ground and hundreds of ulps of slack.
    let forward = pseudo_mercator_4326_to_3857();
    let inverse = ok(forward.inverse());
    for [lon, lat] in sample_lon_lat() {
        let out = transformed(&forward, [lat, lon]);
        let back = transformed(&inverse, out);
        assert!(
            (back[0] - lat).abs() <= 1.0e-9
                && circular_lon_difference(back[1], lon).abs() <= 1.0e-9,
            "round trip moved ({lon}, {lat}) to ({}, {})",
            back[1],
            back[0],
        );
    }
}

#[test]
fn mercator_variant_a_round_trip_stays_within_the_series_bound() {
    // The asserted 2.0e-10 degree decomposes into named parts. It is the
    // measured global series-truncation ceiling (1.12e-10 degree, from
    // the kernel header's sweep, re-demonstrated by the characterization
    // test below) plus headroom that exceeds the f64 rounding
    // contribution of the trip (a few 1e-13 degree at these magnitudes)
    // by two orders. Longitude is closed-form both ways and
    // machine-tight.
    let forward = makassar_forward();
    let inverse = ok(forward.inverse());
    for [lon, lat] in sample_lon_lat() {
        let out = transformed(&forward, [lon, lat]);
        let back = transformed(&inverse, out);
        assert!(
            (back[1] - lat).abs() <= 2.0e-10,
            "latitude round trip moved {lat} to {}",
            back[1],
        );
        assert!(
            circular_lon_difference(back[0], lon).abs() <= 1.0e-9,
            "longitude round trip moved {lon} to {}",
            back[0],
        );
    }
}

#[test]
fn mercator_eccentricity_beyond_the_characterized_range_refuses() {
    // The input is a valid ellipsoid and the method is defined there.
    // What is missing is a characterized result, and the refusal says
    // exactly that, with the fixed wording byte-asserted. At the
    // boundary itself construction succeeds, since the flattening below
    // is the one whose derived first eccentricity is exactly 0.12 in
    // f64.
    let refused_ellipsoid = ok(geodesia::Ellipsoid::from_flattening(
        local_id("beyond-range"),
        6_377_397.155,
        0.008_486_006_150_190_573,
    ));
    let f = refused_ellipsoid.flattening();
    let eccentricity = (f * (2.0 - f)).sqrt();
    let result = MercatorAParams::new(
        ProjectionDirection::GeographicToProjected,
        &refused_ellipsoid,
        0.0,
        110.0,
        0.997,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("an eccentricity beyond the characterized range must refuse");
    };
    assert_eq!(
        error.to_string(),
        format!(
            "outside the characterized range of EPSG:9804: eccentricity {eccentricity} \
             exceeds 0.12; the defining series' truncation is characterized only up to that \
             value"
        ),
    );
    let boundary_ellipsoid = ok(geodesia::Ellipsoid::from_flattening(
        local_id("at-the-boundary"),
        6_377_397.155,
        0.007_226_108_320_731_471,
    ));
    let bf = boundary_ellipsoid.flattening();
    // Bit identity is the claim. The probe's derived eccentricity is
    // exactly the boundary value in f64, so the comparison is on bits.
    assert_eq!(
        (bf * (2.0 - bf)).sqrt().to_bits(),
        0.12_f64.to_bits(),
        "the probe must sit exactly on the boundary"
    );
    let built = MercatorAParams::new(
        ProjectionDirection::GeographicToProjected,
        &boundary_ellipsoid,
        0.0,
        110.0,
        0.997,
        0.0,
        0.0,
    );
    assert!(
        built.is_ok(),
        "the boundary itself is inside the characterized range"
    );

    // The pin from above. The smallest flattening whose derived
    // eccentricity exceeds the bound (derivation plateaus for one more
    // ulp of flattening, so this is two ulps above the boundary
    // flattening) gives exactly the next representable value above
    // 0.12, and it refuses. Together with the exact-boundary
    // construction this pins the comparison at the edge, since a bound
    // at any other value fails one of the two.
    let just_above = ok(geodesia::Ellipsoid::from_flattening(
        local_id("just-above-the-boundary"),
        6_377_397.155,
        0.007_226_108_320_731_473,
    ));
    let jf = just_above.flattening();
    let just_above_e = (jf * (2.0 - jf)).sqrt();
    assert_eq!(
        just_above_e.to_bits(),
        0.12_f64.next_up().to_bits(),
        "the probe must sit one ulp above the boundary"
    );
    let result = MercatorAParams::new(
        ProjectionDirection::GeographicToProjected,
        &just_above,
        0.0,
        110.0,
        0.997,
        0.0,
        0.0,
    );
    let Err(error) = result else {
        panic!("one ulp above the boundary must refuse");
    };
    assert_eq!(
        error.to_string(),
        format!(
            "outside the characterized range of EPSG:9804: eccentricity {just_above_e} \
             exceeds 0.12; the defining series' truncation is characterized only up to that \
             value"
        ),
    );
}

// ===========================================================================
// The fitness-note split and the construction refusals
// ===========================================================================

#[test]
fn mercator_pseudo_mercator_explanation_carries_the_fitness_note() {
    let explanation = pseudo_mercator_4326_to_3857().explanation().to_string();
    assert!(
        explanation.contains(
            "Exact for its own definition; not a conformal ellipsoidal projection. Positions, \
             scale, and angles on this grid differ from ellipsoidal Mercator; it is a \
             visualization convention, not a measurement surface."
        ),
        "the note must render: {explanation}"
    );
}

#[test]
fn mercator_variant_a_explanation_carries_the_series_inverse_note() {
    // The note for every method whose defining inverse is a truncated
    // series. The engine computes the defining series exactly, and that
    // the series does not exactly invert its forward is a fitness
    // property the explanation says out loud. The numbers stay in the
    // tolerance report.
    let explanation = makassar_forward().explanation().to_string();
    assert!(
        explanation.contains(
            "Inverse is the defining series; forward then inverse reproduces the input to \
             within its truncation, characterized in the tolerance report."
        ),
        "the note must render: {explanation}"
    );
    assert!(
        !explanation.contains("visualization convention"),
        "variant A must not inherit the Pseudo Mercator caveat: {explanation}"
    );
    assert!(explanation.contains("EPSG:9804"), "{explanation}");
}

#[test]
fn mercator_nonzero_latitude_of_origin_refuses_at_construction() {
    // The registry requires the value zero; accepting and ignoring a
    // nonzero value would be a silent reinterpretation.
    let datum = bessel_datum();
    for result in [
        MercatorAParams::new(
            ProjectionDirection::GeographicToProjected,
            datum.ellipsoid(),
            1.0,
            110.0,
            0.997,
            0.0,
            0.0,
        )
        .err(),
        WebMercatorParams::new(
            ProjectionDirection::GeographicToProjected,
            cat::wgs84_ellipsoid(),
            -0.5,
            0.0,
            0.0,
            0.0,
        )
        .err(),
    ] {
        let Some(error) = result else {
            panic!("a nonzero latitude of natural origin must refuse");
        };
        assert!(
            error
                .to_string()
                .contains("natural origin is on the equator")
        );
    }
}

#[test]
fn mercator_projection_pipeline_requires_matching_frames() {
    // A projection changes representation, never datum, so endpoints on
    // different frames refuse at construction, as for the
    // geographic/geocentric conversion.
    let source = geographic_lon_lat("makassar-geographic", bessel_datum());
    let other_datum = ok(geodesia::GeodeticDatum::new(
        local_id("other-frame"),
        ok(geodesia::Ellipsoid::from_inverse_flattening(
            local_id("other-ellipsoid"),
            6_377_397.155,
            299.152_812_8,
        )),
        cat::greenwich().clone(),
    )
    .build());
    let target = projected("mismatched-projected", other_datum, makassar_record());
    let step = ok(Step::new(
        Method::MercatorVariantA(makassar_params(ProjectionDirection::GeographicToProjected)),
        lon_lat_axes(),
        None,
    ));
    let result = Pipeline::builder(&source, &target).step(step).build();
    let Err(error) = result else {
        panic!("mismatched frames must refuse");
    };
    assert!(
        error
            .to_string()
            .contains("source and target must reference the same frame"),
        "{error}"
    );
}
