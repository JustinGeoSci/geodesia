// tests/reference/extent.rs

//! Extents: bounding boxes with inclusive edges, antimeridian crossing,
//! and the conservative containment vocabulary.
//!
//! Outside a box is definitely outside the area of use; inside never
//! strengthens an accuracy claim. A non-finite query is a typed error.

use geodesia::catalog::core as cat;
use geodesia::{ConstructionError, Containment, Extent, GeographicBbox};

fn bbox(west: f64, south: f64, east: f64, north: f64) -> GeographicBbox {
    match GeographicBbox::new(west, south, east, north) {
        Ok(b) => b,
        Err(error) => panic!("test bbox must be valid: {error}"),
    }
}

fn contains(b: &GeographicBbox, lon: f64, lat: f64) -> Containment {
    match b.contains(lon, lat) {
        Ok(c) => c,
        Err(error) => panic!("finite query must be answerable: {error}"),
    }
}

#[test]
fn extent_ordinary_box_contains_and_excludes() {
    let b = bbox(-10.0, -5.0, 10.0, 5.0);
    assert!(!b.crosses_antimeridian());
    assert_eq!(contains(&b, 0.0, 0.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 10.5, 0.0), Containment::Outside);
    assert_eq!(contains(&b, 0.0, 5.5), Containment::Outside);
    assert_eq!(contains(&b, -170.0, 0.0), Containment::Outside);
}

#[test]
fn extent_antimeridian_crossing_box_contains_and_excludes() {
    // A synthetic Aleutian-like box, west 170 and east -170: it covers the
    // longitudes across the antimeridian, not the long way around.
    let b = bbox(170.0, 40.0, -170.0, 60.0);
    assert!(b.crosses_antimeridian());
    assert_eq!(contains(&b, 175.0, 50.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, -175.0, 50.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 180.0, 50.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, -180.0, 50.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 0.0, 50.0), Containment::Outside);
    assert_eq!(contains(&b, 169.9, 50.0), Containment::Outside);
    assert_eq!(contains(&b, -169.9, 50.0), Containment::Outside);
}

#[test]
fn extent_registry_antimeridian_box_behaves() {
    // The real registry case: EPSG:6318's area of use,
    // BBOX[14.92,167.65,74.71,-63.88] (south, west, north, east).
    let Some(extent) = cat::nad83_2011_geographic_2d().extent() else {
        panic!("EPSG:6318 must carry its extent");
    };
    let q = |lon: f64, lat: f64| match extent.contains(lon, lat) {
        Ok(c) => c,
        Err(error) => panic!("finite query must be answerable: {error}"),
    };
    // Kansas: inside.
    assert_eq!(q(-98.0, 38.5), Containment::WithinBoundingBox);
    // Attu Island (Aleutians, east of 167.65°E): inside across the
    // antimeridian.
    assert_eq!(q(172.9, 52.9), Containment::WithinBoundingBox);
    // Paris: outside.
    assert_eq!(q(2.35, 48.85), Containment::Outside);
    // South of the box: outside.
    assert_eq!(q(-98.0, 10.0), Containment::Outside);
}

#[test]
fn extent_boundaries_are_inclusive() {
    // The box is closed, so every edge and corner is within.
    let b = bbox(-10.0, -5.0, 10.0, 5.0);
    assert_eq!(contains(&b, -10.0, 0.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 10.0, 0.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 0.0, -5.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 0.0, 5.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 10.0, 5.0), Containment::WithinBoundingBox);
}

#[test]
fn extent_antimeridian_aliases_are_one_meridian() {
    // +180 and -180 name the same meridian, in both box spellings.
    let east_edge = bbox(170.0, -10.0, 180.0, 10.0);
    assert_eq!(
        contains(&east_edge, -180.0, 0.0),
        Containment::WithinBoundingBox
    );
    assert_eq!(
        contains(&east_edge, 180.0, 0.0),
        Containment::WithinBoundingBox
    );
    let west_edge = bbox(-180.0, -10.0, -170.0, 10.0);
    assert_eq!(
        contains(&west_edge, 180.0, 0.0),
        Containment::WithinBoundingBox
    );
    assert_eq!(
        contains(&west_edge, -180.0, 0.0),
        Containment::WithinBoundingBox
    );
}

#[test]
fn extent_longitudes_wrap_by_whole_turns() {
    let b = bbox(170.0, 40.0, -170.0, 60.0);
    // 190° names the meridian at -170°: inside the crossing box.
    assert_eq!(contains(&b, 190.0, 50.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, -190.0, 50.0), Containment::WithinBoundingBox);
    assert_eq!(contains(&b, 360.0, 50.0), Containment::Outside);
}

#[test]
fn extent_out_of_range_latitude_is_outside_every_box() {
    // A finite latitude beyond the poles is outside by plain comparison;
    // it never wraps and never errors.
    let b = bbox(-180.0, -90.0, 180.0, 90.0);
    assert_eq!(contains(&b, 0.0, 90.5), Containment::Outside);
    assert_eq!(contains(&b, 0.0, -90.5), Containment::Outside);
}

#[test]
fn extent_non_finite_queries_are_typed_errors() {
    // Garbage in is a typed error out, never a plausible-looking answer.
    let b = bbox(-10.0, -5.0, 10.0, 5.0);
    assert!(matches!(
        b.contains(f64::NAN, 0.0),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
    assert!(matches!(
        b.contains(0.0, f64::INFINITY),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
    let extent = Extent::BoundingBox(b);
    assert!(matches!(
        extent.contains(f64::NEG_INFINITY, 0.0),
        Err(ConstructionError::NonFiniteValue { .. })
    ));
}

#[test]
fn extent_invalid_boxes_are_refused() {
    assert!(GeographicBbox::new(-181.0, 0.0, 10.0, 10.0).is_err());
    assert!(GeographicBbox::new(0.0, 20.0, 10.0, 10.0).is_err()); // south > north
    assert!(GeographicBbox::new(0.0, f64::NAN, 10.0, 10.0).is_err());
    // West > east is NOT invalid. It is the antimeridian crossing.
    assert!(GeographicBbox::new(170.0, 0.0, -170.0, 10.0).is_ok());
}

#[test]
fn extent_containment_vocabulary_states_the_asymmetry() {
    // The two answers are distinct values with the conservative reading:
    // Outside is definitive; WithinBoundingBox is not an accuracy claim.
    // (The rustdoc on `Containment` carries the normative wording; here we
    // pin the vocabulary itself.)
    assert_ne!(Containment::Outside, Containment::WithinBoundingBox);
}
