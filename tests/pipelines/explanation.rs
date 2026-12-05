// tests/pipelines/explanation.rs

//! The explanation: every field readable, datum notes on a caller-stated
//! pipeline, and the composed extent in each of its states.

use geodesia::catalog::core as cat;
use geodesia::{
    AccuracySource, ComposedAccuracy, DefinitionalStatus, Extent, FallbackRecord, GeographicBbox,
    Method, ObjectId, Pipeline, PipelineProvenance, Step,
};

fn boxed(west: f64, south: f64, east: f64, north: f64) -> Extent {
    match GeographicBbox::new(west, south, east, north) {
        Ok(bbox) => Extent::BoundingBox(bbox),
        Err(error) => panic!("test bbox must be valid: {error}"),
    }
}

fn swap_with_extent(extent: Extent) -> Step {
    crate::common::ok(Step::new(
        Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
        crate::common::lon_lat_axes(),
        Some(extent),
    ))
}

#[test]
fn explanation_every_field_is_readable() {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    );
    let explanation = pipeline.explanation();
    // Endpoints: identities and kind summaries.
    assert_eq!(explanation.source().id().to_string(), "OGC:CRS84");
    assert_eq!(explanation.source().kind(), "geographic, 2D");
    assert_eq!(explanation.target().id(), &ObjectId::epsg(4326));
    // Provenance: caller-stated, the only kind this crate builds.
    assert_eq!(explanation.provenance(), PipelineProvenance::CallerStated);
    // Steps: identity, name, parameter source, accuracy contribution.
    assert_eq!(explanation.steps().len(), 1);
    let step = &explanation.steps()[0];
    assert_eq!(step.method(), &ObjectId::epsg(9843));
    assert_eq!(step.method_name(), "Axis Order Reversal (2D)");
    assert_eq!(step.parameter_source(), &AccuracySource::CallerSupplied);
    assert!(matches!(
        step.accuracy().status(),
        DefinitionalStatus::Exact
    ));
    assert!(step.accuracy().fitness().is_empty());
    // Composed accuracy, with its rendering rule.
    assert_eq!(explanation.accuracy(), &ComposedAccuracy::Exact);
    // Composed extent: none stated here.
    assert!(explanation.extent().is_none());
    // Datum notes: same datum on both ends, so none.
    assert!(explanation.datum_notes().is_empty());
    // Catalog version: the core catalog versions with the crate.
    assert!(explanation.catalog_version().is_none());
    // Fallback: structurally present, always none.
    assert_eq!(explanation.fallback(), FallbackRecord::None);
}

#[test]
fn explanation_datum_notes_ride_a_caller_stated_pipeline() {
    // "Transform NAD83 to WGS 84, no realization given": the caller states
    // the pipeline, it builds, and the ambiguity rides the explanation in
    // the engine's voice. The step is the identity degree conversion; the
    // interfaces agree, the datums do not.
    let source = crate::common::crs_4269();
    let pipeline = crate::common::ok(
        Pipeline::builder(&source, cat::wgs84_geographic_2d())
            .step(crate::common::identity_degree_step())
            .build(),
    );
    let explanation = pipeline.explanation();
    assert_eq!(explanation.datum_notes().len(), 1);
    let note = &explanation.datum_notes()[0];
    assert_eq!(note.source_datum(), &ObjectId::epsg(6269));
    assert_eq!(note.target_datum(), &ObjectId::epsg(6326));
    assert_eq!(note.target_ensemble_accuracy_m(), Some(2.0));
    // The rendering carries the report, indented, with its own first line.
    let rendered = explanation.to_string();
    assert!(rendered.contains("datum notes:"));
    assert!(rendered.contains(
        "datum ambiguity: a transformation from EPSG:4269 to EPSG:4326 cannot be characterized without a realization choice"
    ));
    assert!(rendered.contains("ensemble accuracy 2 m"));
}

#[test]
fn explanation_composed_extent_is_the_intersection_box() {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::ogc_crs84())
            .step(swap_with_extent(boxed(-20.0, -10.0, 10.0, 30.0)))
            .step(crate::common::ok(Step::new(
                Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
                crate::common::lat_lon_axes(),
                Some(boxed(-5.0, -40.0, 25.0, 20.0)),
            )))
            .build(),
    );
    let explanation = pipeline.explanation();
    let Some(Extent::BoundingBox(bbox)) = explanation.extent() else {
        panic!("a single-box intersection must be stated");
    };
    // Exact comparisons, since the intersection selects stored edges.
    assert_eq!(bbox.west_deg().to_bits(), (-5.0_f64).to_bits());
    assert_eq!(bbox.south_deg().to_bits(), (-10.0_f64).to_bits());
    assert_eq!(bbox.east_deg().to_bits(), 10.0_f64.to_bits());
    assert_eq!(bbox.north_deg().to_bits(), 20.0_f64.to_bits());
    assert!(
        explanation
            .to_string()
            .contains("area of use: longitude -5 to 10, latitude -10 to 20")
    );
}

/// Composes two single-box steps in the given order and returns the
/// composed box and the rendered explanation.
fn compose_pair(first: Extent, second: Extent) -> (GeographicBbox, String) {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::ogc_crs84())
            .step(swap_with_extent(first))
            .step(crate::common::ok(Step::new(
                Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
                crate::common::lat_lon_axes(),
                Some(second),
            )))
            .build(),
    );
    let explanation = pipeline.explanation();
    let Some(Extent::BoundingBox(bbox)) = explanation.extent() else {
        panic!("a single-box intersection must be stated");
    };
    (bbox.clone(), explanation.to_string())
}

/// # Signed-zero edges compose to one fixed sign
///
/// When two step extents meet at an edge stated as 0.0 by one and -0.0
/// by the other, the composed edge has a fixed sign on every platform.
/// West and south intersect through a maximum, which orders -0.0 below
/// +0.0 and so yields +0.0; east and north intersect through a minimum,
/// which yields -0.0. Which points a step accepts never depends on this
/// (each step checks its own extent, and comparisons treat the two zeros
/// as equal). What it fixes is the composed extent the explanation
/// returns and the "area of use" line it renders. Both step orders are
/// exercised, so the result is independent of argument order.
#[test]
fn explanation_signed_zero_edges_compose_to_a_fixed_sign() {
    // West and south meet at zero, and the maximum yields +0.0.
    let low_negative = boxed(-0.0, -0.0, 20.0, 30.0);
    let low_positive = boxed(0.0, 0.0, 10.0, 20.0);
    for (first, second) in [
        (low_negative.clone(), low_positive.clone()),
        (low_positive, low_negative),
    ] {
        let (bbox, rendered) = compose_pair(first, second);
        assert_eq!(bbox.west_deg().to_bits(), 0.0_f64.to_bits());
        assert_eq!(bbox.south_deg().to_bits(), 0.0_f64.to_bits());
        assert!(
            rendered.contains("area of use: longitude 0 to 10, latitude 0 to 20"),
            "{rendered}"
        );
    }
    // East and north meet at zero, and the minimum yields -0.0.
    let high_positive = boxed(-20.0, -30.0, 0.0, 0.0);
    let high_negative = boxed(-10.0, -20.0, -0.0, -0.0);
    for (first, second) in [
        (high_positive.clone(), high_negative.clone()),
        (high_negative, high_positive),
    ] {
        let (bbox, rendered) = compose_pair(first, second);
        assert_eq!(bbox.east_deg().to_bits(), (-0.0_f64).to_bits());
        assert_eq!(bbox.north_deg().to_bits(), (-0.0_f64).to_bits());
        assert!(
            rendered.contains("area of use: longitude -10 to -0, latitude -20 to -0"),
            "{rendered}"
        );
    }
}

#[test]
fn explanation_disjoint_and_crossing_extents_are_stated() {
    // Disjoint boxes give an empty composed extent, said plainly.
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::ogc_crs84())
            .step(swap_with_extent(boxed(-20.0, -10.0, -15.0, 10.0)))
            .step(crate::common::ok(Step::new(
                Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
                crate::common::lat_lon_axes(),
                Some(boxed(15.0, -10.0, 20.0, 10.0)),
            )))
            .build(),
    );
    let explanation = pipeline.explanation();
    assert!(explanation.extent().is_none());
    assert!(
        explanation
            .to_string()
            .contains("the step extents do not overlap")
    );
    // With an antimeridian-crossing extent in the mix the intersection is
    // not one box, and the rendering says so instead of inventing one.
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::ogc_crs84())
            .step(swap_with_extent(boxed(170.0, -10.0, -170.0, 10.0)))
            .step(crate::common::ok(Step::new(
                Method::AxisOrderChange(geodesia::AxisOrderConfig::Swap2D),
                crate::common::lat_lon_axes(),
                Some(boxed(-180.0, -10.0, 180.0, 10.0)),
            )))
            .build(),
    );
    let explanation = pipeline.explanation();
    assert!(explanation.extent().is_none());
    assert!(
        explanation
            .to_string()
            .contains("not representable as a single box")
    );
}

#[test]
fn explanation_is_the_pipeline_display() {
    let pipeline = crate::common::ok(
        Pipeline::builder(cat::ogc_crs84(), cat::wgs84_geographic_2d())
            .step(crate::common::swap_step_crs84_to_4326())
            .build(),
    );
    assert_eq!(pipeline.to_string(), pipeline.explanation().to_string());
}
