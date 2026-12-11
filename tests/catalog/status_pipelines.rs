// tests/catalog/status_pipelines.rs

//! Status in pipelines: the deprecation lines, the strict construction
//! refusal, the catalog version line, core-only explanations unchanged,
//! and the multi-box extent in composition, rendering, and the per-point
//! area check.

use geodesia::catalog::Catalog;
use geodesia::point::Coord2;
use geodesia::{
    Axis, AxisOrderConfig, Crs, CrsDefinition, Extent, GeographicBbox, Method, Pipeline,
    PipelineConstructionError, Step, TransformOptions,
};

use crate::world::{record_catalog, test_object_id};

fn loaded_crs(code: u32) -> Crs {
    let catalog = record_catalog();
    match catalog.crs(&test_object_id(code)) {
        Ok(entry) => entry.into_value(),
        Err(error) => panic!("the test CRS must load: {error}"),
    }
}

fn loaded_step(code: u32) -> Step {
    let catalog = record_catalog();
    match catalog.transformation(&test_object_id(code)) {
        Ok(entry) => entry.into_value(),
        Err(error) => panic!("the test transformation must load: {error}"),
    }
}

fn axes_of(crs: &Crs) -> Vec<Axis> {
    match crs.definition() {
        CrsDefinition::Geographic { cs, .. } => cs.axes().to_vec(),
        CrsDefinition::Geocentric { cs, .. } | CrsDefinition::Projected { cs, .. } => {
            cs.axes().to_vec()
        }
        _ => panic!("the test world holds no other CRS kind"),
    }
}

/// A swap pipeline from the deprecated CRS to the current one with the
/// other axis order, entirely inside the loaded world.
fn deprecated_endpoint_pipeline() -> Result<Pipeline, PipelineConstructionError> {
    let source = loaded_crs(22);
    let target = loaded_crs(25);
    let swap = Step::new(
        Method::AxisOrderChange(AxisOrderConfig::Swap2D),
        axes_of(&source),
        None,
    )?;
    Pipeline::builder(&source, &target).step(swap).build()
}

#[test]
fn status_deprecated_endpoint_renders_its_line() {
    let pipeline = match deprecated_endpoint_pipeline() {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the lenient build must succeed: {error}"),
    };
    let rendered = pipeline.explanation().to_string();
    assert!(
        rendered.contains(
            "\n  deprecated: TEST:22 (test geographic (old)); the registry names TEST:21 as \
             its replacement\n"
        ),
        "the deprecation line must render: {rendered}"
    );
}

#[test]
fn status_catalog_version_line_names_the_loaded_catalog() {
    let pipeline = match deprecated_endpoint_pipeline() {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the lenient build must succeed: {error}"),
    };
    let explanation = pipeline.explanation();
    let Some(version) = explanation.catalog_version() else {
        panic!("a loaded component fills the catalog version slot");
    };
    assert_eq!(
        version.as_str(),
        "Test Dataset 1.0 (geodesia-tests 0.0.0, complete)"
    );
    assert!(
        explanation
            .to_string()
            .contains("\n  catalog version: Test Dataset 1.0 (geodesia-tests 0.0.0, complete)\n"),
        "the catalog version line must render"
    );
}

#[test]
fn status_strict_builder_refuses_a_deprecated_endpoint() {
    let source = loaded_crs(22);
    let target = loaded_crs(25);
    let swap = match Step::new(
        Method::AxisOrderChange(AxisOrderConfig::Swap2D),
        axes_of(&source),
        None,
    ) {
        Ok(step) => step,
        Err(error) => panic!("the swap step must build: {error}"),
    };
    let refused = Pipeline::builder(&source, &target)
        .step(swap)
        .strict()
        .build();
    let Err(PipelineConstructionError::DeprecatedComponent { component }) = refused else {
        panic!("strict mode refuses a deprecated component");
    };
    assert_eq!(component, test_object_id(22));
    assert_eq!(
        PipelineConstructionError::DeprecatedComponent { component }.to_string(),
        "strict mode refuses a deprecated component: TEST:22"
    );
}

/// A geocentric pipeline through the loaded, deprecated transformation.
fn deprecated_step_pipeline() -> Result<Pipeline, PipelineConstructionError> {
    let source = loaded_crs(24);
    let target = loaded_crs(26);
    Pipeline::builder(&source, &target)
        .step(loaded_step(43))
        .build()
}

#[test]
fn status_deprecated_step_renders_and_strict_refuses() {
    let pipeline = match deprecated_step_pipeline() {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the lenient build must succeed: {error}"),
    };
    let rendered = pipeline.explanation().to_string();
    assert!(
        rendered.contains(
            "\n  deprecated: TEST:43 (test transformation (old)); the registry names \
             EPSG:1238 as its replacement\n"
        ),
        "the deprecated step line must render: {rendered}"
    );
    let source = loaded_crs(24);
    let target = loaded_crs(26);
    let refused = Pipeline::builder(&source, &target)
        .step(loaded_step(43))
        .strict()
        .build();
    let Err(PipelineConstructionError::DeprecatedComponent { component }) = refused else {
        panic!("strict mode refuses a deprecated step");
    };
    assert_eq!(component, test_object_id(43));
}

#[test]
fn status_core_only_explanations_are_unchanged() {
    let swap = match Step::new(
        Method::AxisOrderChange(AxisOrderConfig::Swap2D),
        crate::common::lat_lon_axes(),
        None,
    ) {
        Ok(step) => step,
        Err(error) => panic!("the swap step must build: {error}"),
    };
    let source = geodesia::catalog::core::wgs84_geographic_2d();
    let target = geodesia::catalog::core::ogc_crs84();
    let pipeline = match Pipeline::builder(source, target).step(swap).build() {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the core pipeline must build: {error}"),
    };
    let rendered = pipeline.explanation().to_string();
    assert!(
        rendered.contains("\n  catalog version: the core catalog versions with the crate\n"),
        "a core-only pipeline keeps its existing catalog line: {rendered}"
    );
    assert!(
        !rendered.contains("deprecated:"),
        "a core-only pipeline carries no deprecation line: {rendered}"
    );
    assert!(pipeline.explanation().catalog_version().is_none());
}

// ===========================================================================
// Multi-box extents
// ===========================================================================

fn bbox(west: f64, south: f64, east: f64, north: f64) -> GeographicBbox {
    match GeographicBbox::new(west, south, east, north) {
        Ok(bbox) => bbox,
        Err(error) => panic!("the test box must be valid: {error}"),
    }
}

/// The test world's two usage boxes, as the loader builds them.
fn two_boxes() -> Extent {
    Extent::Boxes(vec![
        bbox(-10.0, 40.0, 0.0, 50.0),
        bbox(20.0, -5.0, 30.0, 5.0),
    ])
}

fn swap_with_extent(extent: Extent) -> Step {
    match Step::new(
        Method::AxisOrderChange(AxisOrderConfig::Swap2D),
        crate::common::lon_lat_axes(),
        Some(extent),
    ) {
        Ok(step) => step,
        Err(error) => panic!("the extent step must build: {error}"),
    }
}

fn swap_pipeline(steps: Vec<Step>) -> Pipeline {
    let source = geodesia::catalog::core::ogc_crs84();
    let target = geodesia::catalog::core::wgs84_geographic_2d();
    let mut builder = Pipeline::builder(source, target);
    for step in steps {
        builder = builder.step(step);
    }
    match builder.build() {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the pipeline must build: {error}"),
    }
}

#[test]
fn status_multi_box_extent_renders_each_box() {
    let pipeline = swap_pipeline(vec![swap_with_extent(two_boxes())]);
    let rendered = pipeline.explanation().to_string();
    assert!(
        rendered.contains(
            "\n  area of use: longitude -10 to 0, latitude 40 to 50; longitude 20 to 30, \
             latitude -5 to 5\n"
        ),
        "the multi-box line must render each box in order: {rendered}"
    );
}

#[test]
fn status_multi_box_extent_composes_as_more_than_one_box() {
    // Beside a single box, the intersection is not one box; each step's
    // extent still applies per point.
    let world = match GeographicBbox::new(-180.0, -90.0, 180.0, 90.0) {
        Ok(bbox) => Extent::BoundingBox(bbox),
        Err(error) => panic!("the world box must be valid: {error}"),
    };
    let first = swap_with_extent(two_boxes());
    let second = match Step::new(
        Method::AxisOrderChange(AxisOrderConfig::Swap2D),
        crate::common::lat_lon_axes(),
        Some(world),
    ) {
        Ok(step) => step,
        Err(error) => panic!("the second step must build: {error}"),
    };
    let source = geodesia::catalog::core::ogc_crs84();
    let target = geodesia::catalog::core::ogc_crs84();
    let pipeline = match Pipeline::builder(source, target)
        .step(first)
        .step(second)
        .build()
    {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the two-step pipeline must build: {error}"),
    };
    let rendered = pipeline.explanation().to_string();
    assert!(
        rendered.contains("\n  area of use: not representable as a single box;"),
        "the composition keeps its existing states: {rendered}"
    );
    assert!(pipeline.explanation().extent().is_none());
}

#[test]
fn status_multi_box_extent_drives_the_area_check() {
    let pipeline = swap_pipeline(vec![swap_with_extent(two_boxes())]);
    let points = [
        Coord2 { x: -5.0, y: 45.0 }, // inside the first box
        Coord2 { x: 25.0, y: 0.0 },  // inside the second box
        Coord2 { x: 10.0, y: 20.0 }, // outside both
    ];
    let outcomes = match pipeline.transform_2d(&points, &TransformOptions::new()) {
        Ok(batch) => batch.into_outcomes(),
        Err(error) => panic!("the batch must run: {error}"),
    };
    assert!(
        outcomes[0].transformed().is_some(),
        "inside either box computes clean"
    );
    assert!(
        outcomes[1].transformed().is_some(),
        "inside either box computes clean"
    );
    assert!(
        matches!(outcomes[2], geodesia::PointOutcome::Degraded { .. }),
        "outside every box is explicitly degraded"
    );
}

#[test]
fn status_multi_box_extent_with_an_antimeridian_box() {
    // One of the boxes crosses the antimeridian (west greater than east);
    // containment on the circle holds per box.
    let extent = Extent::Boxes(vec![
        bbox(167.65, 14.92, -63.88, 74.71),
        bbox(-10.0, 40.0, 0.0, 50.0),
    ]);
    let inside_crossing = extent.contains(179.5, 52.0);
    assert!(matches!(
        inside_crossing,
        Ok(geodesia::Containment::WithinBoundingBox)
    ));
    let inside_plain = extent.contains(-5.0, 45.0);
    assert!(matches!(
        inside_plain,
        Ok(geodesia::Containment::WithinBoundingBox)
    ));
    let outside = extent.contains(100.0, 45.0);
    assert!(matches!(outside, Ok(geodesia::Containment::Outside)));
}
