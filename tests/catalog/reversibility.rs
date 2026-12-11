// tests/catalog/reversibility.rs

//! Reversibility: a step whose record the authority marks not reversible
//! refuses `inverse()` before any arithmetic, and every method the engine
//! implements stays invertible.

use geodesia::catalog::Catalog;
use geodesia::{Pipeline, PipelineConstructionError};

use crate::world::{record_catalog, test_object_id};

#[test]
fn reversibility_one_way_step_refuses_inversion() {
    let catalog = record_catalog();
    let entry = match catalog.transformation(&test_object_id(44)) {
        Ok(entry) => entry,
        Err(error) => panic!("the one-way transformation must load: {error}"),
    };
    let source = match catalog.crs(&test_object_id(24)) {
        Ok(crs) => crs.into_value(),
        Err(error) => panic!("the source CRS must load: {error}"),
    };
    let target = match catalog.crs(&test_object_id(26)) {
        Ok(crs) => crs.into_value(),
        Err(error) => panic!("the target CRS must load: {error}"),
    };
    let pipeline = match Pipeline::builder(&source, &target)
        .step(entry.into_value())
        .build()
    {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the forward pipeline must build: {error}"),
    };
    // The refusal comes from the flag, before any arithmetic: the forward
    // pipeline computes, the inverse does not exist.
    let Err(PipelineConstructionError::NotReversible { operation }) = pipeline.inverse() else {
        panic!("a not-reversible method must refuse inversion");
    };
    assert_eq!(operation, test_object_id(44));
    assert_eq!(
        PipelineConstructionError::NotReversible { operation }.to_string(),
        "the authority marks the method of TEST:44 as not reversible; its inverse is not \
         computed"
    );
}

#[test]
fn reversibility_reversible_catalog_steps_still_invert() {
    let catalog = record_catalog();
    let entry = match catalog.transformation(&geodesia::ObjectId::epsg(1238)) {
        Ok(entry) => entry,
        Err(error) => panic!("the mirror transformation must load: {error}"),
    };
    let source = match catalog.crs(&test_object_id(24)) {
        Ok(crs) => crs.into_value(),
        Err(error) => panic!("the source CRS must load: {error}"),
    };
    let target = match catalog.crs(&test_object_id(26)) {
        Ok(crs) => crs.into_value(),
        Err(error) => panic!("the target CRS must load: {error}"),
    };
    let pipeline = match Pipeline::builder(&source, &target)
        .step(entry.into_value())
        .build()
    {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the forward pipeline must build: {error}"),
    };
    let inverse = match pipeline.inverse() {
        Ok(inverse) => inverse,
        Err(error) => panic!("a reversible step must invert: {error}"),
    };
    // The record context travels through inversion: the inverse step
    // still names its record and catalog.
    let rendered = inverse.explanation().to_string();
    assert!(
        rendered.contains("catalog version: Test Dataset 1.0"),
        "the inverse keeps its catalog identity: {rendered}"
    );
}

#[test]
fn reversibility_core_entry_still_inverts() {
    let step = geodesia::catalog::core::wgs72_to_wgs84();
    let source = geodesia::catalog::core::wgs84_geocentric();
    // The core's one transformation runs WGS 72 to WGS 84; its inverse
    // swaps the frame pair and still builds.
    let wgs72_like = {
        let datum = geodesia::catalog::core::wgs72().clone();
        let meter = geodesia::catalog::core::meter().clone();
        let axes = vec![
            geodesia::Axis::new(geodesia::AxisDirection::GeocentricX, meter.clone()),
            geodesia::Axis::new(geodesia::AxisDirection::GeocentricY, meter.clone()),
            geodesia::Axis::new(geodesia::AxisDirection::GeocentricZ, meter),
        ];
        let cs = match geodesia::CartesianCs::new(axes) {
            Ok(cs) => cs,
            Err(error) => panic!("the test CS must build: {error}"),
        };
        match geodesia::Crs::geocentric(crate::common::local_id("wgs72-geocentric"), datum, cs)
            .build()
        {
            Ok(crs) => crs,
            Err(error) => panic!("the test CRS must build: {error}"),
        }
    };
    let pipeline = match Pipeline::builder(&wgs72_like, source).step(step).build() {
        Ok(pipeline) => pipeline,
        Err(error) => panic!("the forward pipeline must build: {error}"),
    };
    if let Err(error) = pipeline.inverse() {
        panic!("every method the engine implements stays invertible: {error}");
    }
}
