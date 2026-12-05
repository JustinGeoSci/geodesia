// tests/pipelines/fitness.rs

//! Fitness notes: one typed entry per note, in each method's fixed
//! order, each rendering its fixed wording, and one explanation line per
//! note.

use geodesia::catalog::core as cat;
use geodesia::{
    Axis, AxisDirection, AxisOrderConfig, CartesianCs, Crs, EllipsoidalCs, FitnessNote, Method,
    ObjectId, Pipeline, ProjectionDirection, Step, TransverseMercatorParams, WebMercatorParams,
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

/// A lon-lat geographic CRS over the WGS 84 ensemble datum.
fn geographic(code: &str) -> Crs {
    ok(Crs::geographic(
        local_id(code),
        cat::wgs84_ensemble().clone(),
        ok(EllipsoidalCs::new(lon_lat_axes())),
    )
    .build())
}

/// A projected CRS over the same datum, carrying the given method code
/// in its conversion record.
fn projected(code: &str, method: u32) -> Crs {
    let base = geodesia::GeographicBase::new(
        local_id("base"),
        cat::wgs84_ensemble().clone(),
        ok(EllipsoidalCs::new(lon_lat_axes())),
    );
    ok(Crs::projected(
        local_id(code),
        base,
        geodesia::ConversionRecord::new(ObjectId::epsg(method), vec![]),
        ok(CartesianCs::new(east_north_meters())),
    )
    .build())
}

fn projection_pipeline(method: Method, method_code: u32) -> Pipeline {
    let step = ok(Step::new(method, lon_lat_axes(), None));
    ok(Pipeline::builder(
        &geographic("fitness-geographic"),
        &projected("fitness-projected", method_code),
    )
    .step(step)
    .build())
}

// ===========================================================================
// Each wording, byte for byte
// ===========================================================================

#[test]
fn fitness_every_note_renders_its_wording() {
    assert_eq!(
        FitnessNote::ExactSevenParameterInverse.to_string(),
        "Linearized rotation matrix; the inverse solves the forward system exactly, so \
         forward then inverse reproduces the input to machine precision.",
    );
    assert_eq!(
        FitnessNote::VisualizationConvention.to_string(),
        "Exact for its own definition; not a conformal ellipsoidal projection. Positions, \
         scale, and angles on this grid differ from ellipsoidal Mercator; it is a \
         visualization convention, not a measurement surface.",
    );
    assert_eq!(
        FitnessNote::SeriesInverse.to_string(),
        "Inverse is the defining series; forward then inverse reproduces the input to within \
         its truncation, characterized in the tolerance report.",
    );
    assert_eq!(
        FitnessNote::JhsFormulaIdentity.to_string(),
        "Computed with the JHS (Kr\u{fc}ger) formulas; more than 4\u{b0} from the central \
         meridian, results differ from the USGS formulas for the same method, and the two \
         must not be mixed.",
    );
}

// ===========================================================================
// Each method's list, in its fixed order
// ===========================================================================

#[test]
fn fitness_transverse_mercator_carries_its_two_notes_in_order() {
    let params = ok(TransverseMercatorParams::new(
        ProjectionDirection::GeographicToProjected,
        cat::wgs84_ellipsoid(),
        0.0,
        3.0,
        0.999_6,
        500_000.0,
        0.0,
    ));
    let pipeline = projection_pipeline(Method::TransverseMercator(params), 9807);
    let explanation = pipeline.explanation();
    assert_eq!(
        explanation.steps()[0].accuracy().fitness(),
        [FitnessNote::SeriesInverse, FitnessNote::JhsFormulaIdentity],
        "the series note comes first, the formula-identity note second",
    );
}

#[test]
fn fitness_pseudo_mercator_carries_the_visualization_note_alone() {
    let params = ok(WebMercatorParams::new(
        ProjectionDirection::GeographicToProjected,
        cat::wgs84_ellipsoid(),
        0.0,
        0.0,
        0.0,
        0.0,
    ));
    let pipeline = projection_pipeline(Method::PopularVisualisationPseudoMercator(params), 1024);
    assert_eq!(
        pipeline.explanation().steps()[0].accuracy().fitness(),
        [FitnessNote::VisualizationConvention],
    );
}

#[test]
fn fitness_structural_method_carries_an_empty_list() {
    // An empty list where nothing needs saying is itself information.
    let step = ok(Step::new(
        Method::AxisOrderChange(AxisOrderConfig::Swap2D),
        lon_lat_axes(),
        None,
    ));
    let source = geographic("swap-source");
    let target = ok(Crs::geographic(
        local_id("swap-target"),
        cat::wgs84_ensemble().clone(),
        ok(EllipsoidalCs::new(vec![
            Axis::new(AxisDirection::North, cat::degree().clone()),
            Axis::new(AxisDirection::East, cat::degree().clone()),
        ])),
    )
    .build());
    let pipeline = ok(Pipeline::builder(&source, &target).step(step).build());
    assert!(
        pipeline.explanation().steps()[0]
            .accuracy()
            .fitness()
            .is_empty()
    );
}

// ===========================================================================
// The explanation layout, one fitness line per note
// ===========================================================================

#[test]
fn fitness_explanation_renders_one_fitness_line_per_note_in_order() {
    let params = ok(TransverseMercatorParams::new(
        ProjectionDirection::GeographicToProjected,
        cat::wgs84_ellipsoid(),
        0.0,
        3.0,
        0.999_6,
        500_000.0,
        0.0,
    ));
    let pipeline = projection_pipeline(Method::TransverseMercator(params), 9807);
    let rendered = pipeline.explanation().to_string();
    // The two notes, each on its own indented line, in list order.
    let series = format!("\n    fitness: {}\n", FitnessNote::SeriesInverse);
    let identity = format!("\n    fitness: {}\n", FitnessNote::JhsFormulaIdentity);
    let series_at = rendered.find(&series);
    let identity_at = rendered.find(&identity);
    assert!(series_at.is_some(), "series line missing: {rendered}");
    assert!(identity_at.is_some(), "identity line missing: {rendered}");
    assert!(
        series_at < identity_at,
        "the notes must render in list order: {rendered}"
    );
    // The step's own line carries the status, never an inline note.
    let step_line = rendered
        .lines()
        .find(|line| line.trim_start().starts_with("step 1:"))
        .map(str::to_string);
    match step_line {
        Some(line) => assert!(
            !line.contains("fitness"),
            "the step line must not carry an inline note: {line}"
        ),
        None => panic!("no step line rendered: {rendered}"),
    }
}
