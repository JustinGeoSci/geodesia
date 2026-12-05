// tests/pipelines/build.rs

//! Building pipelines and steps: every construction refusal, from
//! conversion records, from mismatched endpoints, and from incompatible
//! steps.

use geodesia::catalog::core as cat;
use geodesia::{
    AccuracySource, Axis, AxisDirection, BatchError, ConversionParameter, ConversionRecord, Coord3,
    CrsDefinition, Method, ObjectId, Pipeline, PipelineConstructionError, PipelineEnd, Step,
    TransformOptions, UnitConversionParams,
};

/// A hand-built EPSG:9843 record (the registered method is parameter-less;
/// source-traced in the method module).
fn record_9843() -> ConversionRecord {
    ConversionRecord::new(ObjectId::epsg(9843), Vec::new())
}

/// A deprecated EPSG:1069 record with the given parameters.
fn record_1069(parameters: Vec<ConversionParameter>) -> ConversionRecord {
    ConversionRecord::new(ObjectId::epsg(1069), parameters)
}

fn scalar_parameter(value: f64) -> ConversionParameter {
    // The scalar is dimensionless; the registry states it in the unity
    // scale unit (EPSG:9201-flavored); the test world builds one through
    // the validated unit constructor.
    let unity = match geodesia::Unit::scale(ObjectId::epsg(9201), 1.0) {
        Ok(unit) => unit,
        Err(error) => panic!("unity unit must be valid: {error}"),
    };
    match ConversionParameter::new("Unit conversion scalar", value, unity) {
        Ok(parameter) => parameter,
        Err(error) => panic!("test parameter must be valid: {error}"),
    }
}

#[test]
fn pipeline_3857_record_builds_its_step() {
    // The catalog's EPSG:3857 conversion builds a Popular Visualisation
    // Pseudo Mercator step, given its base ellipsoid and the kernel's
    // lon-lat interface.
    let CrsDefinition::Projected { conversion, .. } = cat::wgs84_pseudo_mercator().definition()
    else {
        panic!("EPSG:3857 must be projected");
    };
    let step = crate::common::ok(Step::from_record(
        conversion,
        AccuracySource::CoreCatalog(ObjectId::epsg(3857)),
        Some(cat::wgs84_ellipsoid()),
        crate::common::lon_lat_axes(),
        &crate::common::east_north_axes(cat::meter()),
        None,
    ));
    assert_eq!(step.method_id().to_string(), "EPSG:1024");
}

#[test]
fn pipeline_structural_record_refuses_an_unexpected_ellipsoid() {
    // The base-ellipsoid argument applies to projection records only; a
    // structural record given one is a caller error, refused rather
    // than silently ignored, so the mistake surfaces where it was made.
    let result = Step::from_record(
        &record_9843(),
        AccuracySource::CallerSupplied,
        Some(cat::wgs84_ellipsoid()),
        crate::common::lat_lon_axes(),
        &crate::common::lon_lat_axes(),
        None,
    );
    let Err(error) = result else {
        panic!("an ellipsoid with a structural record must refuse");
    };
    assert!(
        error
            .to_string()
            .contains("this record's method takes no ellipsoid"),
        "{error}"
    );
}

#[test]
fn pipeline_unimplemented_method_is_refused() {
    // A test-world record naming the
    // Hotine Oblique Mercator (variant A) method, EPSG:9812, which the
    // catalog can describe although the engine does not compute it. No
    // catalog entry exists or is needed, because the refusal fires on
    // method identity at this boundary.
    let record = geodesia::ConversionRecord::new(ObjectId::epsg(9812), vec![]);
    let result = Step::from_record(
        &record,
        AccuracySource::CallerSupplied,
        None,
        crate::common::lon_lat_axes(),
        &crate::common::east_north_axes(cat::meter()),
        None,
    );
    assert_eq!(
        result.err(),
        Some(PipelineConstructionError::MethodNotImplemented {
            method: ObjectId::epsg(9812),
        })
    );
}

#[test]
fn pipeline_9843_record_builds_and_validates_its_interfaces() {
    let step = crate::common::ok(Step::from_record(
        &record_9843(),
        AccuracySource::CallerSupplied,
        None,
        crate::common::lon_lat_axes(),
        &crate::common::lat_lon_axes(),
        None,
    ));
    assert_eq!(step.method_id(), &ObjectId::epsg(9843));
    // A 9843 record whose stated output is not the swap is malformed.
    let result = Step::from_record(
        &record_9843(),
        AccuracySource::CallerSupplied,
        None,
        crate::common::lon_lat_axes(),
        &crate::common::lon_lat_axes(),
        None,
    );
    assert!(matches!(
        result,
        Err(PipelineConstructionError::InvalidParameter { .. })
    ));
}

#[test]
fn pipeline_1069_record_builds() {
    // ftUS to meter on both axes; the registry prints this scalar as
    // 0.304800609601219 (seen on conversion 7972, verified),
    // which agrees with the vetted 1200/3937 within the cross-check
    // tolerance. The scalar is checked, never used as the factor.
    let record = record_1069(vec![scalar_parameter(0.304_800_609_601_219)]);
    let step = crate::common::ok(Step::from_record(
        &record,
        AccuracySource::CallerSupplied,
        None,
        crate::common::east_north_axes(cat::us_survey_foot()),
        &crate::common::east_north_axes(cat::meter()),
        None,
    ));
    // The deprecated vertical-unit record maps onto the general per-axis
    // conversion, whose identity is engine-defined (no authority registers
    // a horizontal change of unit).
    assert_eq!(step.method_id().authority().as_str(), "GEODESIA");
}

#[test]
fn pipeline_1069_record_without_its_scalar_is_refused() {
    let record = record_1069(Vec::new());
    let result = Step::from_record(
        &record,
        AccuracySource::CallerSupplied,
        None,
        crate::common::east_north_axes(cat::us_survey_foot()),
        &crate::common::east_north_axes(cat::meter()),
        None,
    );
    assert_eq!(
        result.err(),
        Some(PipelineConstructionError::MissingParameter {
            parameter: "Unit conversion scalar",
        })
    );
}

#[test]
fn pipeline_1069_record_with_a_wrong_scalar_is_refused() {
    // The international-foot factor offered for a ftUS conversion. It is
    // close, and exactly the conflation the cross-check exists to refuse.
    let record = record_1069(vec![scalar_parameter(0.3048)]);
    let result = Step::from_record(
        &record,
        AccuracySource::CallerSupplied,
        None,
        crate::common::east_north_axes(cat::us_survey_foot()),
        &crate::common::east_north_axes(cat::meter()),
        None,
    );
    assert!(matches!(
        result,
        Err(PipelineConstructionError::InvalidParameter {
            field: "Unit conversion scalar",
            ..
        })
    ));
}

#[test]
fn pipeline_1104_record_builds_vertical_and_refuses_horizontal() {
    let record = ConversionRecord::new(ObjectId::epsg(1104), Vec::new());
    // Vertical: a 3D interface whose only change is the vertical unit.
    let mut output = crate::common::lat_lon_height_axes();
    output[2] = Axis::new(AxisDirection::Up, cat::us_survey_foot().clone());
    let step = crate::common::ok(Step::from_record(
        &record,
        AccuracySource::CallerSupplied,
        None,
        crate::common::lat_lon_height_axes(),
        &output,
        None,
    ));
    assert_eq!(step.method_id(), &ObjectId::epsg(1104));
    assert_eq!(step.method_name(), "Change of Vertical Unit");
    // Horizontal. A 1104 record claiming an easting/northing unit change
    // is malformed, not reinterpreted.
    let result = Step::from_record(
        &record,
        AccuracySource::CallerSupplied,
        None,
        crate::common::east_north_axes(cat::us_survey_foot()),
        &crate::common::east_north_axes(cat::meter()),
        None,
    );
    assert!(matches!(
        result,
        Err(PipelineConstructionError::InvalidParameter {
            field: "EPSG:1104 record",
            ..
        })
    ));
}

#[test]
fn pipeline_empty_chain_is_refused() {
    let result = Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d()).build();
    assert_eq!(result.err(), Some(PipelineConstructionError::EmptyPipeline));
}

#[test]
fn pipeline_endpoint_mismatch_names_its_end() {
    // Source: 4326 is lat-lon, but the step consumes lon-lat.
    let result = Pipeline::builder(cat::wgs84_geographic_2d(), cat::wgs84_geographic_2d())
        .step(crate::common::swap_step_crs84_to_4326())
        .build();
    assert_eq!(
        result.err(),
        Some(PipelineConstructionError::EndpointMismatch {
            end: PipelineEnd::Source,
        })
    );
    // Target. The swap lands on lat-lon, but CRS84 is lon-lat.
    let result = Pipeline::builder(cat::ogc_crs84(), cat::ogc_crs84())
        .step(crate::common::swap_step_crs84_to_4326())
        .build();
    assert_eq!(
        result.err(),
        Some(PipelineConstructionError::EndpointMismatch {
            end: PipelineEnd::Target,
        })
    );
}

#[test]
fn pipeline_incompatible_steps_name_their_position() {
    // Swap lands on lat-lon (degrees); the ftUS step consumes easting and
    // northing in survey feet. The chain disagrees at position 1.
    let result = Pipeline::builder(cat::ogc_crs84(), &crate::common::nc_meter_crs())
        .step(crate::common::swap_step_crs84_to_4326())
        .step(crate::common::ftus_to_meter_step())
        .build();
    assert_eq!(
        result.err(),
        Some(PipelineConstructionError::IncompatibleSteps { position: 1 })
    );
}

#[test]
fn pipeline_invalid_parameters_are_refused() {
    // A pair crossing unit kinds.
    assert!(matches!(
        UnitConversionParams::new(vec![
            (cat::degree().clone(), cat::meter().clone()),
            (cat::meter().clone(), cat::meter().clone()),
        ]),
        Err(PipelineConstructionError::InvalidParameter { .. })
    ));
    // A pair whose source unit is not the input axis unit.
    let pairs = crate::common::ok(UnitConversionParams::new(vec![
        (cat::meter().clone(), cat::us_survey_foot().clone()),
        (cat::meter().clone(), cat::us_survey_foot().clone()),
    ]));
    assert!(matches!(
        Step::new(
            Method::UnitConversion(pairs),
            crate::common::east_north_axes(cat::us_survey_foot()),
            None,
        ),
        Err(PipelineConstructionError::InvalidParameter { .. })
    ));
    // The 2D swap over a 3D interface.
    assert!(matches!(
        Step::new(
            Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
            crate::common::lat_lon_height_axes(),
            None,
        ),
        Err(PipelineConstructionError::InvalidParameter { .. })
    ));
    // An extent on an interface that resolves no longitude or latitude.
    let bbox = match geodesia::GeographicBbox::new(-10.0, -10.0, 10.0, 10.0) {
        Ok(bbox) => bbox,
        Err(error) => panic!("test bbox must be valid: {error}"),
    };
    let pairs = crate::common::ok(UnitConversionParams::new(vec![
        (cat::us_survey_foot().clone(), cat::meter().clone()),
        (cat::us_survey_foot().clone(), cat::meter().clone()),
    ]));
    assert!(matches!(
        Step::new(
            Method::UnitConversion(pairs),
            crate::common::east_north_axes(cat::us_survey_foot()),
            Some(geodesia::Extent::BoundingBox(bbox)),
        ),
        Err(PipelineConstructionError::InvalidParameter {
            field: "step extent",
            ..
        })
    ));
}

#[test]
fn pipeline_arity_mismatch_is_a_batch_error() {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    );
    let result = pipeline.transform_3d(&[Coord3::new(1.0, 2.0, 3.0)], &TransformOptions::new());
    assert_eq!(
        result.err(),
        Some(BatchError::ArityMismatch {
            pipeline_dimension: 2,
            point_dimension: 3,
        })
    );
}

#[test]
fn pipeline_construction_errors_render_their_reasons() {
    let rendered = PipelineConstructionError::MethodNotImplemented {
        method: ObjectId::epsg(1024),
    }
    .to_string();
    assert_eq!(
        rendered,
        "method EPSG:1024 is not implemented by this engine version"
    );
    let rendered = PipelineConstructionError::EmptyPipeline.to_string();
    assert_eq!(rendered, "a pipeline needs at least one step");
}
