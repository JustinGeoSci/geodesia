// tests/pipelines/inverse.rs

//! Inverse pipelines: every structural pipeline inverts, the inverse
//! swaps the endpoints, and round trips hold their bounds.

// Floats are compared exactly on purpose. Every expectation is a stored
// value or a fixed sequence of IEEE 754 operations, so it has one bit pattern.
#![allow(clippy::float_cmp)]

use geodesia::catalog::core as cat;
use geodesia::{Coord2, Coord3, Method, ObjectId, Pipeline, Step, TransformOptions};

fn run_2d(pipeline: &Pipeline, point: Coord2) -> Coord2 {
    let result = match pipeline.transform_2d(&[point], &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    match result.outcomes()[0].transformed() {
        Some(point) => point,
        None => panic!("point must transform: {:?}", result.outcomes()[0]),
    }
}

fn run_3d(pipeline: &Pipeline, point: Coord3) -> Coord3 {
    let result = match pipeline.transform_3d(&[point], &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    match result.outcomes()[0].transformed() {
        Some(point) => point,
        None => panic!("point must transform: {:?}", result.outcomes()[0]),
    }
}

#[test]
fn inverse_every_structural_pipeline_inverts() {
    // 2D swap.
    let swap = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    );
    assert!(swap.inverse().is_ok());
    // Unit conversion.
    let units = crate::common::ok(
        Pipeline::builder(
            cat::nad83_2011_north_carolina_ftus(),
            &crate::common::nc_meter_crs(),
        )
        .step(crate::common::ftus_to_meter_step())
        .build(),
    );
    assert!(units.inverse().is_ok());
    // 3D horizontal swap.
    let source = crate::common::lon_lat_height_crs();
    let swap3d = crate::common::ok(
        Pipeline::builder(&source, crate::common::crs_4979())
            .step(crate::common::ok(Step::new(
                Method::AxisOrderChange(geodesia::AxisOrderConfig::GeographicSwap3D),
                crate::common::lon_lat_height_axes(),
                None,
            )))
            .build(),
    );
    assert!(swap3d.inverse().is_ok());
    // Height-depth flip.
    let down = crate::common::lat_lon_depth_crs();
    let flip = crate::common::ok(
        Pipeline::builder(crate::common::crs_4979(), &down)
            .step(crate::common::ok(Step::new(
                Method::AxisOrderChange(geodesia::AxisOrderConfig::HeightDepthFlip),
                crate::common::lat_lon_height_axes(),
                None,
            )))
            .build(),
    );
    assert!(flip.inverse().is_ok());
}

#[test]
fn inverse_mixed_chain_inverts_and_round_trips() {
    // CRS84 to a lat-lon degree interface, then the identity conversion,
    // two steps inverted in reverse order.
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .step(crate::common::identity_degree_step())
            .build(),
    );
    let inverse = crate::common::ok(pipeline.inverse());
    let original = Coord2::new(-80.84, 35.23);
    let back = run_2d(&inverse, run_2d(&pipeline, original));
    // Axis swap and identity conversion only, so byte identity holds.
    assert_eq!(back.x.to_bits(), original.x.to_bits());
    assert_eq!(back.y.to_bits(), original.y.to_bits());
}

#[test]
fn inverse_swaps_the_endpoints() {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    );
    let inverse = crate::common::ok(pipeline.inverse());
    assert!(inverse.source().same_identity(cat::wgs84_geographic_2d()));
    assert!(inverse.target().same_identity(cat::ogc_crs84()));
    let explanation = inverse.explanation();
    assert_eq!(explanation.source().id(), &ObjectId::epsg(4326));
    assert_eq!(explanation.source().kind(), "geographic, 2D");
}

#[test]
fn inverse_unit_round_trip_stays_within_its_bound() {
    let forward = crate::common::ok(
        Pipeline::builder(
            cat::nad83_2011_north_carolina_ftus(),
            &crate::common::nc_meter_crs(),
        )
        .step(crate::common::ftus_to_meter_step())
        .build(),
    );
    let inverse = crate::common::ok(forward.inverse());
    for &value in &[2_000_000.0, 1.0, -31_500.25, 8.9e9] {
        let original = Coord2::new(value, -value);
        let back = run_2d(&inverse, run_2d(&forward, original));
        // Four roundings at most (two per direction): 4 eps relative.
        let bound = 4.0 * f64::EPSILON * crate::common::magnitude(value);
        assert!(
            crate::common::magnitude(back.x - value) <= bound,
            "{value} came back as {}",
            back.x
        );
        assert!(crate::common::magnitude(back.y + value) <= bound);
    }
}

#[test]
fn inverse_flip_round_trip_is_byte_identical() {
    let down = crate::common::lat_lon_depth_crs();
    let flip = crate::common::ok(
        Pipeline::builder(crate::common::crs_4979(), &down)
            .step(crate::common::ok(Step::new(
                Method::AxisOrderChange(geodesia::AxisOrderConfig::HeightDepthFlip),
                crate::common::lat_lon_height_axes(),
                None,
            )))
            .build(),
    );
    let inverse = crate::common::ok(flip.inverse());
    let original = Coord3::new(35.5, -80.0, 123.456);
    let back = run_3d(&inverse, run_3d(&flip, original));
    assert_eq!(back, original);
}

#[test]
fn inverse_twice_restores_the_original_interfaces() {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    );
    let double = crate::common::ok(crate::common::ok(pipeline.inverse()).inverse());
    assert!(double.source().same_identity(pipeline.source()));
    assert!(double.target().same_identity(pipeline.target()));
    assert_eq!(double.steps().len(), pipeline.steps().len());
    assert_eq!(
        double.steps()[0].method_id(),
        pipeline.steps()[0].method_id()
    );
}

#[test]
fn inverse_batches_echo_their_options() {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    );
    let inverse = crate::common::ok(pipeline.inverse());
    let options = TransformOptions::new().area_check_off();
    let result = match inverse.transform_2d(&[Coord2::new(1.0, 2.0)], &options) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    assert_eq!(result.options(), &options);
    assert!(!result.options().area_check_enabled());
}
