// tests/pipelines/outcome.rs

//! Per-point outcomes: every transform error, degradation outside an
//! extent, the strict mapping, and batch summaries.

// Floats are compared exactly on purpose. Every expectation is a stored
// value or a fixed sequence of IEEE 754 operations, so it has one bit pattern.
#![allow(clippy::float_cmp)]

use geodesia::catalog::core as cat;
use geodesia::{
    Coord2, DegradedFlag, Extent, GeographicBbox, Method, Pipeline, PointOutcome, Step,
    TransformError, TransformOptions,
};

/// The CRS84-to-4326 swap with a caller-supplied extent on the step, a
/// small test box (longitude -10 to 10, latitude -10 to 10) attached so
/// degradation is producible without any numerical method.
fn pipeline_with_extent() -> Pipeline {
    let bbox = match GeographicBbox::new(-10.0, -10.0, 10.0, 10.0) {
        Ok(bbox) => bbox,
        Err(error) => panic!("test bbox must be valid: {error}"),
    };
    let step = crate::common::ok(Step::new(
        Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
        crate::common::lon_lat_axes(),
        Some(Extent::BoundingBox(bbox)),
    ));
    crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(step)
            .build(),
    )
}

fn meter_to_ftus_pipeline() -> Pipeline {
    crate::common::ok(
        Pipeline::builder(
            &crate::common::nc_meter_crs(),
            cat::nad83_2011_north_carolina_ftus(),
        )
        .step(crate::common::meter_to_ftus_step())
        .build(),
    )
}

#[test]
fn outcome_non_finite_input_fails_one_point_and_the_batch_continues() {
    let pipeline = pipeline_with_extent();
    let points = [
        Coord2::new(1.0, 2.0),
        Coord2::new(f64::NAN, 2.0),
        Coord2::new(3.0, f64::INFINITY),
        Coord2::new(4.0, 5.0),
    ];
    let result = match pipeline.transform_2d(&points, &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batches never abort on a point: {error}"),
    };
    assert_eq!(result.outcomes().len(), 4);
    assert!(matches!(
        result.outcomes()[1],
        PointOutcome::Failed(TransformError::NonFiniteInput { axis: 0 })
    ));
    assert!(matches!(
        result.outcomes()[2],
        PointOutcome::Failed(TransformError::NonFiniteInput { axis: 1 })
    ));
    // The finite points still transformed.
    assert_eq!(
        result.outcomes()[0].transformed(),
        Some(Coord2::new(2.0, 1.0))
    );
    assert_eq!(
        result.outcomes()[3].transformed(),
        Some(Coord2::new(5.0, 4.0))
    );
}

#[test]
fn outcome_outside_the_extent_is_computed_and_degraded() {
    let pipeline = pipeline_with_extent();
    // Longitude 20 is outside the test box; the point is still computed.
    let result = match pipeline.transform_2d(&[Coord2::new(20.0, 5.0)], &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let Some((point, flags)) = result.outcomes()[0].degraded() else {
        panic!("expected a degraded point, got {:?}", result.outcomes()[0]);
    };
    assert_eq!(point, Coord2::new(5.0, 20.0));
    assert!(flags.contains(DegradedFlag::OutsideAreaOfUse));
    assert_eq!(flags.len(), 1);
    assert!(!flags.is_empty());
}

#[test]
fn outcome_strict_mode_fails_with_the_same_flags() {
    let pipeline = pipeline_with_extent();
    let point = [Coord2::new(20.0, 5.0)];
    let lenient = match pipeline.transform_2d(&point, &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let strict = match pipeline.transform_2d(&point, &TransformOptions::new().strict()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let Some((_, lenient_flags)) = lenient.outcomes()[0].degraded() else {
        panic!("lenient call must degrade");
    };
    let Some(TransformError::DegradedInStrictMode { flags }) = strict.outcomes()[0].failure()
    else {
        panic!("strict call must fail with the degradation flags");
    };
    assert_eq!(flags, lenient_flags);
}

#[test]
fn outcome_overflow_is_the_typed_non_finite_result() {
    // A near-f64::MAX easting through meter-to-ftUS overflows the
    // intermediate product; the outcome is the typed error, never an
    // infinite coordinate.
    let pipeline = meter_to_ftus_pipeline();
    let result = match pipeline.transform_2d(&[Coord2::new(1.0e308, 0.0)], &TransformOptions::new())
    {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let Some(TransformError::NonFiniteResult {
        axis,
        step_index,
        method,
    }) = result.outcomes()[0].failure()
    else {
        panic!("expected NonFiniteResult, got {:?}", result.outcomes()[0]);
    };
    assert_eq!(*axis, 0);
    assert_eq!(*step_index, 0);
    assert_eq!(method.authority().as_str(), "GEODESIA");
    // And no outcome anywhere carries a non-finite component.
    for outcome in result.outcomes() {
        if let Some(point) = outcome.transformed() {
            assert!(point.x.is_finite() && point.y.is_finite());
        }
    }
}

#[test]
fn outcome_batch_summary_counts_are_exact() {
    let pipeline = pipeline_with_extent();
    let points = [
        Coord2::new(1.0, 2.0),      // transformed
        Coord2::new(20.0, 5.0),     // degraded (outside the box)
        Coord2::new(f64::NAN, 0.0), // failed
        Coord2::new(-5.0, -5.0),    // transformed
        Coord2::new(-20.0, 0.0),    // degraded
    ];
    let result = match pipeline.transform_2d(&points, &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let summary = result.summary();
    assert_eq!(summary.total(), 5);
    assert_eq!(summary.transformed(), 2);
    assert_eq!(summary.degraded(), 2);
    assert_eq!(summary.failed(), 1);
}

#[test]
fn outcome_batch_echoes_its_options() {
    let pipeline = pipeline_with_extent();
    let options = TransformOptions::new().strict();
    let result = match pipeline.transform_2d(&[Coord2::new(1.0, 2.0)], &options) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    assert_eq!(result.options(), &options);
    assert!(result.options().is_strict());
    assert!(result.options().area_check_enabled());
}

#[test]
fn outcome_errors_render_their_reasons() {
    let pipeline = meter_to_ftus_pipeline();
    let result = match pipeline.transform_2d(
        &[Coord2::new(1.0e308, 0.0), Coord2::new(f64::NAN, 0.0)],
        &TransformOptions::new(),
    ) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let Some(overflow) = result.outcomes()[0].failure() else {
        panic!("expected a failure");
    };
    let rendered = overflow.to_string();
    assert!(rendered.contains("outside f64 range"));
    assert!(rendered.contains("GEODESIA:unit-conversion"));
    let Some(door) = result.outcomes()[1].failure() else {
        panic!("expected a failure");
    };
    assert_eq!(door.to_string(), "non-finite input component on axis 0");
}

#[test]
fn outcome_degraded_flags_render() {
    let pipeline = pipeline_with_extent();
    let result = match pipeline.transform_2d(&[Coord2::new(20.0, 5.0)], &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let Some((_, flags)) = result.outcomes()[0].degraded() else {
        panic!("expected a degraded point");
    };
    assert_eq!(flags.to_string(), "outside area of use");
    assert_eq!(
        flags.iter().collect::<Vec<_>>(),
        vec![DegradedFlag::OutsideAreaOfUse]
    );
}
