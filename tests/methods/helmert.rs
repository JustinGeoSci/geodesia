// tests/methods/helmert.rs

//! The Helmert transformations (EPSG:1031, EPSG:1032, EPSG:1033): the
//! Guidance Note 7-2 worked examples under both 7-parameter conventions,
//! exact inverses, the frame-pair rules, and the accuracy each step
//! states.
//!
//! The 7-parameter example is WGS 72 to WGS 84 (tZ 4.5 m, rZ 0.554 arc
//! seconds, dS 0.219 ppm, published to 0.01 m), run under the Position
//! Vector convention and again under the Coordinate Frame convention
//! with the rotation's sign changed. The translations example is WGS 84
//! to ED50 (84.87, 96.49, 116.95 m, published to 0.01 m).

use geodesia::catalog::core as cat;
use geodesia::{
    Axis, AxisDirection, BatchError, CartesianCs, ComposedAccuracy, Coord3, Crs,
    GeocentricTranslationsParams, HelmertSevenParams, Method, Pipeline, PipelineConstructionError,
    PipelineEnd, PointOutcome, Step, TransformOptions,
};

use crate::common::{local_id, ok};

// ===========================================================================
// Test world, geocentric CRSs over the frames the examples name
// ===========================================================================

fn geocentric_axes() -> Vec<Axis> {
    vec![
        Axis::new(AxisDirection::GeocentricX, cat::meter().clone()),
        Axis::new(AxisDirection::GeocentricY, cat::meter().clone()),
        Axis::new(AxisDirection::GeocentricZ, cat::meter().clone()),
    ]
}

fn geocentric_crs(code: &str, datum: geodesia::GeodeticDatum) -> Crs {
    let cs = match CartesianCs::new(geocentric_axes()) {
        Ok(cs) => cs,
        Err(error) => panic!("geocentric CS must build: {error}"),
    };
    match Crs::geocentric(local_id(code), datum, cs).build() {
        Ok(crs) => crs,
        Err(error) => panic!("geocentric CRS must build: {error}"),
    }
}

fn wgs72_geocentric() -> Crs {
    geocentric_crs("wgs72-geocentric", cat::wgs72().clone())
}

/// A synthetic single-realization frame for the examples whose frames the
/// core catalog does not hold (the ED50 side of the translations
/// example). The example tests the arithmetic, and the frame-pair rules
/// are tested against real and synthetic frames alike.
fn test_frame(code: &str) -> geodesia::GeodeticDatum {
    match geodesia::GeodeticDatum::new(
        local_id(code),
        cat::wgs84_ellipsoid().clone(),
        cat::greenwich().clone(),
    )
    .build()
    {
        Ok(datum) => datum,
        Err(error) => panic!("test frame must build: {error}"),
    }
}

// The GN 7-2 7-parameter example, Position Vector convention.
const GN72_PV_T: [f64; 3] = [0.0, 0.0, 4.5];
const GN72_PV_R: [f64; 3] = [0.0, 0.0, 0.554];
const GN72_PV_S: f64 = 0.219;
const GN72_IN: [f64; 3] = [3_657_660.66, 255_768.55, 5_201_382.11];
const GN72_OUT: [f64; 3] = [3_657_660.78, 255_778.43, 5_201_387.75];

/// The example point and its published result are both printed to 0.01 m,
/// and the published result was computed from unrounded values, so the
/// reproduction bound is the output print rounding plus the propagated
/// input print rounding (sqrt(3) x 0.005 m), with the method's own error
/// at the sub-micrometer scale underneath.
const GN72_TOLERANCE_M: f64 = 0.015;

fn pv_method() -> Method {
    Method::PositionVectorTransformation(HelmertSevenParams::new(GN72_PV_T, GN72_PV_R, GN72_PV_S))
}

fn cf_method() -> Method {
    // The same transformation under the Coordinate Frame convention.
    // Only the rotation changes sign, per the registry's own statement
    // of the 1032/1033 relationship.
    Method::CoordinateFrameRotation(HelmertSevenParams::new(
        GN72_PV_T,
        [0.0, 0.0, -0.554],
        GN72_PV_S,
    ))
}

fn wgs72_to_wgs84(method: Method) -> Pipeline {
    let step = ok(Step::transformation(
        method,
        cat::wgs72().id().clone(),
        cat::wgs84_ensemble().id().clone(),
        // The caller's accuracy claim for the example transformation,
        // the registry-stated 2.0 m figure for this parameter family.
        2.0,
        None,
    ));
    ok(
        Pipeline::builder(&wgs72_geocentric(), cat::wgs84_geocentric())
            .step(step)
            .build(),
    )
}

fn one(pipeline: &Pipeline, point: [f64; 3], options: &TransformOptions) -> PointOutcome<Coord3> {
    match pipeline.transform_3d(
        &[Coord3 {
            x: point[0],
            y: point[1],
            z: point[2],
        }],
        options,
    ) {
        Ok(batch) => {
            let mut outcomes = batch.into_outcomes();
            outcomes.remove(0)
        }
        Err(error) => panic!("batch must run: {error}"),
    }
}

fn transformed(pipeline: &Pipeline, point: [f64; 3]) -> [f64; 3] {
    match one(pipeline, point, &TransformOptions::new()).transformed() {
        Some(result) => [result.x, result.y, result.z],
        None => panic!("point must transform"),
    }
}

// ===========================================================================
// The worked examples
// ===========================================================================

#[test]
fn helmert_gn72_position_vector_example_reproduces() {
    let result = transformed(&wgs72_to_wgs84(pv_method()), GN72_IN);
    for axis in 0..3 {
        assert!(
            crate::common::magnitude(result[axis] - GN72_OUT[axis]) <= GN72_TOLERANCE_M,
            "axis {axis}: computed {} expected {}",
            result[axis],
            GN72_OUT[axis],
        );
    }
}

#[test]
fn helmert_gn72_coordinate_frame_example_reproduces() {
    let result = transformed(&wgs72_to_wgs84(cf_method()), GN72_IN);
    for axis in 0..3 {
        assert!(
            crate::common::magnitude(result[axis] - GN72_OUT[axis]) <= GN72_TOLERANCE_M,
            "axis {axis}: computed {} expected {}",
            result[axis],
            GN72_OUT[axis],
        );
    }
}

#[test]
fn helmert_two_conventions_agree_exactly_on_mirrored_parameters() {
    // Same declared transformation, two conventions, sign-mirrored
    // rotations, and identical arithmetic, bit for bit.
    let pv = transformed(&wgs72_to_wgs84(pv_method()), GN72_IN);
    let cf = transformed(&wgs72_to_wgs84(cf_method()), GN72_IN);
    // Bit identity is the claim, so the comparison is on the bits.
    let pv_bits = pv.map(f64::to_bits);
    let cf_bits = cf.map(f64::to_bits);
    assert!(
        pv_bits == cf_bits,
        "conventions must mirror exactly: {pv:?} vs {cf:?}"
    );
}

#[test]
fn helmert_gn72_geocentric_translations_example_reproduces() {
    // WGS 84 to ED50, North Sea, which is pure addition, published to
    // 0.01 m. It is the only worked example for this variant. The ED50
    // side runs as a synthetic test frame, because the core catalog does
    // not hold ED50 and the example tests the arithmetic, not the
    // registry.
    let source = geocentric_crs("wgs84-like", cat::wgs84_ensemble().clone());
    let target = geocentric_crs("ed50-like", test_frame("ed50-equivalent"));
    let step = ok(Step::transformation(
        Method::GeocentricTranslations(GeocentricTranslationsParams::new([84.87, 96.49, 116.95])),
        cat::wgs84_ensemble().id().clone(),
        local_id("ed50-equivalent"),
        // The caller's claim for the example set; GN 7-2 publishes the
        // parameters without an accuracy, so the test states a nominal
        // figure and the explanation marks it as the caller's.
        10.0,
        None,
    ));
    let pipeline = ok(Pipeline::builder(&source, &target).step(step).build());
    let result = transformed(&pipeline, [3_771_793.97, 140_253.34, 5_124_304.35]);
    let expected = [3_771_878.84, 140_349.83, 5_124_421.30];
    for axis in 0..3 {
        assert!(
            crate::common::magnitude(result[axis] - expected[axis]) <= 0.011,
            "axis {axis}: computed {} expected {}",
            result[axis],
            expected[axis],
        );
    }
}

// ===========================================================================
// Machine-tight round trips (D42: the exact inverse)
// ===========================================================================

/// Machine precision for a geocentric round trip. Coordinates are order
/// 1e7 m, f64 resolution there is about 2e-9 m, and the trip is a dozen
/// floating-point operations, so 1e-7 m holds slack of a few hundred
/// ulps while still asserting an exact inverse, not an approximate one.
const MACHINE_TIGHT_M: f64 = 1.0e-7;

fn sample_points() -> Vec<[f64; 3]> {
    vec![
        GN72_IN,
        [6_378_137.0, 0.0, 0.0],
        [0.0, 0.0, 6_356_752.3],
        [-2_578_000.0, -504_900.0, 5_792_900.0],
        [-4_087_095.478, 2_977_467.559, -3_875_457.429],
        [371.0, -5_783_593.614, 2_679_326.11],
    ]
}

#[test]
fn helmert_seven_parameter_round_trip_is_machine_tight() {
    // Both conventions, including a stress parameter set with large
    // translations, rotations, and scale, where a sign-reversal inverse
    // errs by centimeters.
    let stress = HelmertSevenParams::new([500.0, -150.0, 550.0], [0.2, 0.3, 0.9], -25.0);
    let methods = [
        pv_method(),
        cf_method(),
        Method::PositionVectorTransformation(stress),
        Method::CoordinateFrameRotation(stress),
    ];
    for method in methods {
        let forward = wgs72_to_wgs84(method);
        let inverse = ok(forward.inverse());
        for point in sample_points() {
            let round = transformed(&inverse, transformed(&forward, point));
            for axis in 0..3 {
                assert!(
                    crate::common::magnitude(round[axis] - point[axis]) <= MACHINE_TIGHT_M,
                    "round trip not machine-tight at {point:?} axis {axis}: {}",
                    round[axis] - point[axis],
                );
            }
        }
    }
}

#[test]
fn helmert_translations_round_trip_is_machine_tight() {
    let source = geocentric_crs("wgs84-like", cat::wgs84_ensemble().clone());
    let target = geocentric_crs("ed50-like", test_frame("ed50-equivalent"));
    let step = ok(Step::transformation(
        Method::GeocentricTranslations(GeocentricTranslationsParams::new([84.87, 96.49, 116.95])),
        cat::wgs84_ensemble().id().clone(),
        local_id("ed50-equivalent"),
        10.0,
        None,
    ));
    let forward = ok(Pipeline::builder(&source, &target).step(step).build());
    let inverse = ok(forward.inverse());
    for point in sample_points() {
        let round = transformed(&inverse, transformed(&forward, point));
        for axis in 0..3 {
            // One addition and one subtraction, at most one ulp of the
            // largest intermediate per axis.
            assert!(
                crate::common::magnitude(round[axis] - point[axis]) <= 2.0e-9,
                "translation round trip must be machine-tight at {point:?}",
            );
        }
    }
}

// ===========================================================================
// Frame-pair semantics
// ===========================================================================

#[test]
fn helmert_identical_frame_pair_refuses_at_step_construction() {
    let result = Step::transformation(
        pv_method(),
        cat::wgs72().id().clone(),
        cat::wgs72().id().clone(),
        2.0,
        None,
    );
    match result {
        Err(PipelineConstructionError::InvalidParameter { reason, .. }) => {
            assert_eq!(
                reason,
                "source and target frames are identical; a transformation changes frames",
            );
        }
        other => panic!("expected the identical-frames refusal, got {other:?}"),
    }
}

#[test]
fn helmert_single_realization_endpoints_match_the_pair_exactly() {
    // NAD83(2011) at the source against a pair declared from WGS 72:
    // single realizations match exactly or refuse.
    let source = geocentric_crs("nad83-geocentric", cat::nad83_2011().clone());
    let step = ok(Step::transformation(
        pv_method(),
        cat::wgs72().id().clone(),
        cat::wgs84_ensemble().id().clone(),
        2.0,
        None,
    ));
    let result = Pipeline::builder(&source, cat::wgs84_geocentric())
        .step(step)
        .build();
    match result {
        Err(PipelineConstructionError::FramePairMismatch(detail)) => {
            assert_eq!(detail.declared_source.to_string(), "EPSG:6322");
            assert_eq!(detail.found_source.to_string(), "EPSG:1116");
        }
        other => panic!("expected the frame-pair refusal, got {other:?}"),
    }
}

#[test]
fn helmert_pair_is_ordered_and_the_inverse_swaps_it() {
    let forward = wgs72_to_wgs84(pv_method());
    let inverse = ok(forward.inverse());
    let Some((from, to)) = inverse.steps()[0].frame_pair() else {
        panic!("the inverted step must carry the swapped pair");
    };
    assert_eq!(from.to_string(), "EPSG:6326");
    assert_eq!(to.to_string(), "EPSG:6322");
    // The swapped pair means the forward pipeline's CRSs no longer fit in
    // the forward order; building forward endpoints against the inverted
    // step must refuse.
    let step = ok(Step::transformation(
        pv_method(),
        cat::wgs84_ensemble().id().clone(),
        cat::wgs72().id().clone(),
        2.0,
        None,
    ));
    let result = Pipeline::builder(&wgs72_geocentric(), cat::wgs84_geocentric())
        .step(step)
        .build();
    // The source is WGS 72, a single realization, against a declared
    // WGS 84 source, so it is refused in order.
    assert!(matches!(
        result,
        Err(PipelineConstructionError::FramePairMismatch(_))
    ));
}

#[test]
fn helmert_ensemble_endpoint_builds_with_note_and_priced_contribution() {
    let pipeline = wgs72_to_wgs84(pv_method());
    // The target endpoint is the WGS 84 ensemble (EPSG:6326, 2.0 m), so
    // the composed accuracy carries the caller's 2.0 m claim plus the
    // ensemble spread as its own line.
    let ComposedAccuracy::UpperBound { meters, .. } = pipeline.accuracy() else {
        panic!("a stated step composes to an upper bound");
    };
    assert!(
        crate::common::magnitude(meters - 4.0) < 1e-12,
        "2.0 claim + 2.0 spread, got {meters}"
    );
    assert_eq!(pipeline.accuracy().ensemble_spreads().len(), 1);
    let spread = &pipeline.accuracy().ensemble_spreads()[0];
    assert_eq!(spread.ensemble().to_string(), "EPSG:6326");
    let rendered = pipeline.explanation().to_string();
    assert!(
        rendered.contains(
            "target endpoint references datum ensemble EPSG:6326 (spread 2 m); ensemble \
             membership of the declared frame pair is not verifiable without catalog data, so \
             the spread is carried as its own accuracy contribution."
        ),
        "rendered: {rendered}",
    );
    assert!(
        rendered.contains("includes 2 m: datum ensemble spread (EPSG:6326, registry-stated)"),
        "rendered: {rendered}",
    );
}

#[test]
fn helmert_ensemble_source_endpoint_is_priced_the_same_way() {
    // The inverse runs from the WGS 84 ensemble to WGS 72, so the ensemble
    // now sits at the source end. Its spread must still be carried as its
    // own contribution, at the source end, and composed into the total.
    let inverse = ok(wgs72_to_wgs84(pv_method()).inverse());
    let spreads = inverse.accuracy().ensemble_spreads();
    assert_eq!(spreads.len(), 1, "one priced allowance");
    assert_eq!(spreads[0].end(), PipelineEnd::Source);
    assert_eq!(spreads[0].ensemble().to_string(), "EPSG:6326");
    let ComposedAccuracy::UpperBound { meters, .. } = inverse.accuracy() else {
        panic!("a stated step composes to an upper bound");
    };
    assert!(
        crate::common::magnitude(meters - 4.0) < 1e-12,
        "2.0 claim + 2.0 spread, got {meters}"
    );
}

#[test]
fn helmert_strict_mode_refuses_an_ensemble_endpoint_before_any_point() {
    let pipeline = wgs72_to_wgs84(pv_method());
    let result = pipeline.transform_3d(
        &[Coord3 {
            x: GN72_IN[0],
            y: GN72_IN[1],
            z: GN72_IN[2],
        }],
        &TransformOptions::new().strict(),
    );
    match result {
        Err(error @ BatchError::StrictEnsembleEndpoint { .. }) => {
            // The (P7) wording, byte-asserted.
            assert_eq!(
                error.to_string(),
                "strict mode: target endpoint references datum ensemble EPSG:6326 (spread 2 m); \
                 ensemble membership of the declared frame pair is not verifiable without \
                 catalog data"
            );
        }
        other => panic!("expected the strict ensemble refusal, got {other:?}"),
    }
}

// ===========================================================================
// Accuracy vocabulary
// ===========================================================================

#[test]
fn helmert_unstated_accuracy_is_refused() {
    let result = Step::new(pv_method(), geocentric_axes(), None);
    match result {
        Err(PipelineConstructionError::AccuracyUnstatable { method }) => {
            assert_eq!(method, "Position Vector transformation (geocentric domain)");
        }
        other => panic!("expected AccuracyUnstatable, got {other:?}"),
    }
    let rendered = match Step::new(pv_method(), geocentric_axes(), None) {
        Err(error) => error.to_string(),
        Ok(_) => panic!("must refuse"),
    };
    assert_eq!(
        rendered,
        "accuracy unstatable: caller-supplied Position Vector transformation (geocentric \
         domain) parameters carry no stated accuracy; state the caller's accuracy claim or use \
         a catalog entry",
    );
}

#[test]
fn helmert_caller_claim_and_fitness_note_render_in_the_explanation() {
    let rendered = wgs72_to_wgs84(pv_method()).explanation().to_string();
    assert!(rendered.contains("EPSG:1033"), "rendered: {rendered}");
    assert!(
        rendered.contains("Position Vector transformation (geocentric domain)"),
        "rendered: {rendered}",
    );
    assert!(
        rendered.contains("stated accuracy 2 m (caller-supplied)"),
        "rendered: {rendered}",
    );
    assert!(
        rendered.contains(
            "Linearized rotation matrix; the inverse solves the forward system exactly, so \
             forward then inverse reproduces the input to machine precision."
        ),
        "rendered: {rendered}",
    );
    // The fitness list. The 7-parameter conventions carry exactly the
    // one note, as a typed entry in the method's fixed order.
    let pipeline = wgs72_to_wgs84(pv_method());
    let explanation = pipeline.explanation();
    assert_eq!(
        explanation.steps()[0].accuracy().fitness(),
        [geodesia::FitnessNote::ExactSevenParameterInverse],
    );
}

#[test]
fn helmert_mismatch_error_renders_the_ordered_pair_sentence() {
    let source = geocentric_crs("nad83-geocentric", cat::nad83_2011().clone());
    let step = ok(Step::transformation(
        pv_method(),
        cat::wgs72().id().clone(),
        cat::wgs84_ensemble().id().clone(),
        2.0,
        None,
    ));
    let error = match Pipeline::builder(&source, cat::wgs84_geocentric())
        .step(step)
        .build()
    {
        Err(error) => error.to_string(),
        Ok(_) => panic!("must refuse"),
    };
    assert_eq!(
        error,
        "endpoints must match the declared frame pair in order (EPSG:6322 to EPSG:6326); found \
         EPSG:1116 to EPSG:6326",
    );
}

// ===========================================================================
// The catalog transformation entry and its provenance
// ===========================================================================

#[test]
fn helmert_catalog_entry_matches_its_cited_sources() {
    // The guidance note states translations (0, 0, 4.5) m, rotations
    // (0, 0, 0.554) arc seconds, scale difference 0.219 ppm; the agency
    // publication states the same transformation as correction formulas
    // with the 2.0 m accuracy. Bit equality, because the entry claims the
    // sources' own figures, not approximations of them.
    let step = cat::wgs72_to_wgs84();
    let Method::PositionVectorTransformation(params) = step.method() else {
        panic!("the entry must be the Position Vector method");
    };
    assert_eq!(
        params.translations_m().map(f64::to_bits),
        [0.0, 0.0, 4.5].map(f64::to_bits)
    );
    assert_eq!(
        params.rotations_arcsec().map(f64::to_bits),
        [0.0, 0.0, 0.554].map(f64::to_bits)
    );
    assert_eq!(params.scale_ppm().to_bits(), 0.219_f64.to_bits());
    let Some((from, to)) = step.frame_pair() else {
        panic!("the entry must declare its frame pair");
    };
    assert_eq!(from.to_string(), "EPSG:6322");
    assert_eq!(to.to_string(), "EPSG:6326");
    assert!(
        step.extent().is_none(),
        "the agency source states no extent"
    );
    match step.accuracy().status() {
        geodesia::DefinitionalStatus::Stated { meters, source } => {
            assert_eq!(meters.to_bits(), 2.0_f64.to_bits());
            assert_eq!(source.to_string(), "core catalog (EPSG:1238)");
        }
        other => panic!("the entry must carry its stated accuracy, got {other:?}"),
    }
}

#[test]
fn helmert_catalog_entry_is_registry_1238_not_1237() {
    // The registry holds two WGS 72 to WGS 84 transformations whose only
    // parameter difference is the scale: 1238 states 0.219 ppm (this
    // entry, the guidance note's figure, and the agency Table's
    // 1.4 / 6378135) while 1237 states 0.2263 ppm. The distinction is
    // asserted so the two can never be conflated by a later edit.
    let step = cat::wgs72_to_wgs84();
    let Method::PositionVectorTransformation(params) = step.method() else {
        panic!("the entry must be the Position Vector method");
    };
    assert_eq!(params.scale_ppm().to_bits(), 0.219_f64.to_bits());
    assert_ne!(params.scale_ppm().to_bits(), 0.2263_f64.to_bits());
    // The agency Table's own scale term reproduces the entry's figure at
    // its stated precision: 1.4 m over the WGS 72 semi-major axis.
    let table_e1_ppm = 1.4 / 6_378_135.0 * 1.0e6;
    assert!(crate::common::magnitude(table_e1_ppm - params.scale_ppm()) < 0.0005);
    assert!(crate::common::magnitude(table_e1_ppm - 0.2263) > 0.005);
}

#[test]
fn helmert_catalog_entry_transforms_the_guidance_note_example() {
    // The entry's parameters are the guidance note's worked example, so
    // the example's input must reproduce its output through the catalog
    // step itself (same print tolerance as the caller-supplied run).
    let source = wgs72_geocentric();
    let pipeline = ok(Pipeline::builder(&source, cat::wgs84_geocentric())
        .step(cat::wgs72_to_wgs84())
        .build());
    let result = transformed(&pipeline, GN72_IN);
    for axis in 0..3 {
        assert!(
            crate::common::magnitude(result[axis] - GN72_OUT[axis]) <= 0.015,
            "axis {axis}: computed {} expected {}",
            result[axis],
            GN72_OUT[axis],
        );
    }
    let explanation = pipeline.explanation().to_string();
    assert!(
        explanation.contains("core catalog (EPSG:1238)"),
        "the sourced accuracy must render: {explanation}"
    );
}
