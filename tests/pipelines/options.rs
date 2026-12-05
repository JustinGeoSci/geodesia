// tests/pipelines/options.rs

//! Checking options: the standard posture, the named departures, and
//! the three postures on one input.

use geodesia::catalog::core as cat;
use geodesia::{
    Coord2, DegradedFlag, Extent, GeographicBbox, Method, Pipeline, Step, TransformError,
    TransformOptions,
};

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

#[test]
fn options_default_construction_is_the_standard_posture() {
    let options = TransformOptions::new();
    assert!(options.area_check_enabled());
    assert!(!options.is_strict());
}

#[test]
fn options_departures_are_named() {
    let strict = TransformOptions::new().strict();
    assert!(strict.is_strict());
    assert!(strict.area_check_enabled());
    let unchecked = TransformOptions::new().area_check_off();
    assert!(!unchecked.area_check_enabled());
    assert!(!unchecked.is_strict());
}

#[test]
fn options_three_postures_differ_on_the_same_input() {
    let pipeline = pipeline_with_extent();
    // Longitude 20 lies outside the step's stated extent.
    let outside = [Coord2::new(20.0, 5.0)];

    // Lenient (the constructed posture): computed and degraded.
    let lenient = match pipeline.transform_2d(&outside, &TransformOptions::new()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let Some((point, flags)) = lenient.outcomes()[0].degraded() else {
        panic!("lenient must degrade, got {:?}", lenient.outcomes()[0]);
    };
    assert_eq!(point, Coord2::new(5.0, 20.0));
    assert!(flags.contains(DegradedFlag::OutsideAreaOfUse));

    // Strict: refused, carrying the same flags.
    let strict = match pipeline.transform_2d(&outside, &TransformOptions::new().strict()) {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    let Some(TransformError::DegradedInStrictMode {
        flags: strict_flags,
    }) = strict.outcomes()[0].failure()
    else {
        panic!("strict must refuse, got {:?}", strict.outcomes()[0]);
    };
    assert_eq!(strict_flags, flags);

    // Check off: computed with no flag, the caller having said so.
    let unchecked = match pipeline.transform_2d(&outside, &TransformOptions::new().area_check_off())
    {
        Ok(result) => result,
        Err(error) => panic!("batch must run: {error}"),
    };
    assert_eq!(
        unchecked.outcomes()[0].transformed(),
        Some(Coord2::new(5.0, 20.0))
    );
}

#[test]
fn options_inside_the_extent_every_posture_transforms() {
    let pipeline = pipeline_with_extent();
    let inside = [Coord2::new(5.0, 5.0)];
    for options in [
        TransformOptions::new(),
        TransformOptions::new().strict(),
        TransformOptions::new().area_check_off(),
    ] {
        let result = match pipeline.transform_2d(&inside, &options) {
            Ok(result) => result,
            Err(error) => panic!("batch must run: {error}"),
        };
        assert_eq!(
            result.outcomes()[0].transformed(),
            Some(Coord2::new(5.0, 5.0))
        );
        assert_eq!(result.options(), &options);
    }
}
