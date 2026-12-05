// tests/pipelines/transform.rs

//! Transforming through structural pipelines: hand-checkable values,
//! the full explanation renderings, and round trips.

// Floats are compared exactly on purpose. Every expectation is a stored
// value or a fixed sequence of IEEE 754 operations, so it has one bit pattern.
#![allow(clippy::float_cmp)]

use geodesia::catalog::core as cat;
use geodesia::{Coord2, Coord3, Pipeline, PointOutcome, TransformOptions};

fn transformed_2d(pipeline: &Pipeline, point: Coord2) -> Coord2 {
    let result = match pipeline.transform_2d(&[point], &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    match result.outcomes()[0].transformed() {
        Some(point) => point,
        None => panic!("point must transform: {:?}", result.outcomes()[0]),
    }
}

fn transformed_3d(pipeline: &Pipeline, point: Coord3) -> Coord3 {
    let result = match pipeline.transform_3d(&[point], &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    match result.outcomes()[0].transformed() {
        Some(point) => point,
        None => panic!("point must transform: {:?}", result.outcomes()[0]),
    }
}

fn crs84_to_4326() -> Pipeline {
    crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    )
}

fn ftus_to_meter() -> Pipeline {
    crate::common::ok(
        Pipeline::builder(
            cat::nad83_2011_north_carolina_ftus(),
            &crate::common::nc_meter_crs(),
        )
        .step(crate::common::ftus_to_meter_step())
        .build(),
    )
}

#[test]
fn pipeline_crs84_to_4326_is_the_exact_axis_swap() {
    let pipeline = crs84_to_4326();
    // Hand-checkable: CRS84 carries (longitude, latitude); 4326 carries
    // (latitude, longitude). Paris at about 2.35 E, 48.85 N.
    let out = transformed_2d(&pipeline, Coord2::new(2.35, 48.85));
    assert_eq!(out, Coord2::new(48.85, 2.35));
    // Byte identity on negative values and signed zero.
    let out = transformed_2d(&pipeline, Coord2::new(-0.0, -171.5));
    assert_eq!(out.x.to_bits(), (-171.5_f64).to_bits());
    assert_eq!(out.y.to_bits(), (-0.0_f64).to_bits());
}

#[test]
fn pipeline_crs84_to_4326_explanation_renders() {
    let rendered = crs84_to_4326().explanation().to_string();
    let expected = "pipeline: OGC:CRS84 (geographic, 2D) to EPSG:4326 (geographic, 2D)\n  provenance: caller-stated\n  step 1: EPSG:9843 \"Axis Order Reversal (2D)\"; parameters: caller-supplied; definitionally exact\n  accuracy: definitionally exact; implementation agreement is characterized in the versioned tolerance reports\n  area of use: no composed extent stated\n  datum notes: none\n  catalog version: the core catalog versions with the crate\n  fallback: none";
    assert_eq!(rendered, expected);
}

#[test]
fn pipeline_ftus_to_meter_matches_hand_values() {
    let pipeline = ftus_to_meter();
    // The zone's false-origin easting is exactly 2,000,000 ftUS, which is
    // 2,000,000 * (1200/3937) m = 609,601.219202438... m. The expectation
    // is computed by the same documented operation sequence (multiply by
    // the vetted factor, divide by 1), so it is bit-identical, and the
    // decimal check pins it to the registry-printed value.
    let out = transformed_2d(&pipeline, Coord2::new(2_000_000.0, 0.0));
    let expected = 2_000_000.0 * (1200.0 / 3937.0) / 1.0;
    assert_eq!(out.x, expected);
    assert!(crate::common::magnitude(out.x - 609_601.219_202_438_4) < 1e-6);
    assert_eq!(out.y, 0.0);
}

#[test]
fn pipeline_ftus_explanation_renders_the_engine_defined_method() {
    let rendered = ftus_to_meter().explanation().to_string();
    let expected = "pipeline: EPSG:6543 (projected) to GEODESIA-TEST:nc-meter (projected)\n  provenance: caller-stated\n  step 1: GEODESIA:unit-conversion \"Unit conversion (per axis)\" (engine-defined; no authority registers this operation); parameters: caller-supplied; definitionally exact\n  accuracy: definitionally exact; implementation agreement is characterized in the versioned tolerance reports\n  area of use: no composed extent stated\n  datum notes: none\n  catalog version: the core catalog versions with the crate\n  fallback: none";
    assert_eq!(rendered, expected);
}

#[test]
fn pipeline_axis_round_trip_is_byte_identical() {
    let forward = crs84_to_4326();
    let inverse = crate::common::ok(forward.inverse());
    for &(x, y) in &[
        (0.0, 0.0),
        (-0.0, 0.0),
        (179.999_999, -89.5),
        (-180.0, 90.0),
        (2.35, 48.85),
        (1.0e-300, -1.0e300),
    ] {
        let there = transformed_2d(&forward, Coord2::new(x, y));
        let back = transformed_2d(&inverse, there);
        assert_eq!(back.x.to_bits(), x.to_bits(), "x at ({x}, {y})");
        assert_eq!(back.y.to_bits(), y.to_bits(), "y at ({x}, {y})");
    }
}

#[test]
fn pipeline_unit_round_trip_stays_within_its_bound() {
    let forward = ftus_to_meter();
    let inverse = crate::common::ok(forward.inverse());
    // Each conversion is one multiplication and one division (at most
    // 0.5 ulp each), so a round trip carries at most four roundings:
    // |back - v| <= 4 * eps/2 * |v| (first order). The asserted bound,
    // 4 eps relative, doubles that margin.
    for &value in &[1.0, 2_000_000.0, 123_456.789, -987_654.321, 3.9e-12, 7.2e12] {
        let there = transformed_2d(&forward, Coord2::new(value, value));
        let back = transformed_2d(&inverse, there);
        let bound = 4.0 * f64::EPSILON * crate::common::magnitude(value);
        assert!(
            crate::common::magnitude(back.x - value) <= bound,
            "{value}: came back as {}",
            back.x
        );
    }
    // Zero converts exactly in both directions.
    let there = transformed_2d(&forward, Coord2::new(0.0, 0.0));
    let back = transformed_2d(&inverse, there);
    assert_eq!(back, Coord2::new(0.0, 0.0));
}

#[test]
fn pipeline_geographic_3d_horizontal_swap_runs_end_to_end() {
    let source = crate::common::lon_lat_height_crs();
    let pipeline = crate::common::ok(
        Pipeline::builder(&source, crate::common::crs_4979())
            .step(crate::common::ok(geodesia::Step::new(
                geodesia::Method::AxisOrderChange(geodesia::AxisOrderConfig::GeographicSwap3D),
                crate::common::lon_lat_height_axes(),
                None,
            )))
            .build(),
    );
    let out = transformed_3d(&pipeline, Coord3::new(-80.0, 35.5, 123.456));
    assert_eq!(out, Coord3::new(35.5, -80.0, 123.456));
    // Self-inverse, byte identical.
    let inverse = crate::common::ok(pipeline.inverse());
    let back = transformed_3d(&inverse, out);
    assert_eq!(back, Coord3::new(-80.0, 35.5, 123.456));
}

#[test]
fn pipeline_height_depth_flip_negates_the_vertical_exactly() {
    let up = crate::common::crs_4979();
    let down = crate::common::lat_lon_depth_crs();
    let pipeline = crate::common::ok(
        Pipeline::builder(up, &down)
            .step(crate::common::ok(geodesia::Step::new(
                geodesia::Method::AxisOrderChange(geodesia::AxisOrderConfig::HeightDepthFlip),
                crate::common::lat_lon_height_axes(),
                None,
            )))
            .build(),
    );
    let out = transformed_3d(&pipeline, Coord3::new(35.5, -80.0, 42.25));
    assert_eq!(out, Coord3::new(35.5, -80.0, -42.25));
    // A zero height flips to negative zero, which compares equal and
    // returns to positive zero on the way back.
    let out = transformed_3d(&pipeline, Coord3::new(0.0, 0.0, 0.0));
    assert_eq!(out.z, 0.0);
    let back = transformed_3d(&crate::common::ok(pipeline.inverse()), out);
    assert_eq!(back.z.to_bits(), 0.0_f64.to_bits());
}

#[test]
fn pipeline_outcomes_project_honestly() {
    // The named projections answer only their own state.
    let pipeline = crs84_to_4326();
    let result = match pipeline.transform_2d(&[Coord2::new(1.0, 2.0)], &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let outcome = &result.outcomes()[0];
    assert!(outcome.transformed().is_some());
    assert!(outcome.degraded().is_none());
    assert!(outcome.failure().is_none());
    assert!(matches!(outcome, PointOutcome::Transformed(_)));
}
