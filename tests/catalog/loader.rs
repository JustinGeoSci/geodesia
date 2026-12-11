// tests/catalog/loader.rs

//! Loader: every lookup outcome (found, not found, invalid, not
//! buildable, deprecated), names and axis names, the decimal parse with
//! unit conversion, sexagesimal decoding, and multi-usage extents.

use geodesia::catalog::{Catalog, LookupError, Status};
use geodesia::{
    AccuracySource, Containment, CrsDefinition, DefinitionalStatus, Extent, Method, ObjectId,
    PipelineConstructionError, UnitKind, decode_sexagesimal,
};

use crate::world::{record_catalog, test_object_id};

fn epsg(code: u32) -> ObjectId {
    ObjectId::epsg(code)
}

#[test]
fn loader_unit_lookup_parses_the_factor_once() {
    let catalog = record_catalog();
    let meter = match catalog.unit(&epsg(9001)) {
        Ok(entry) => entry,
        Err(error) => panic!("the meter must load: {error}"),
    };
    assert_eq!(meter.name(), "metre");
    assert_eq!(meter.status(), Status::Current);
    assert_eq!(meter.value().kind(), UnitKind::Linear);
    assert_eq!(meter.value().base_factor().to_bits(), 1.0_f64.to_bits());
    // The degree's factor is the parse of the registry text, one correct
    // rounding of "0.0174532925199433".
    let degree = match catalog.unit(&epsg(9102)) {
        Ok(entry) => entry,
        Err(error) => panic!("the degree must load: {error}"),
    };
    let parsed: f64 = match "0.0174532925199433".parse() {
        Ok(value) => value,
        Err(error) => panic!("the text must parse: {error}"),
    };
    assert_eq!(degree.value().base_factor().to_bits(), parsed.to_bits());
}

#[test]
fn loader_not_found_names_the_identity() {
    let catalog = record_catalog();
    let Err(LookupError::NotFound { id }) = catalog.unit(&epsg(999_999)) else {
        panic!("an absent identity must be not found");
    };
    assert_eq!(id, epsg(999_999));
    let Err(error) = catalog.crs(&epsg(999_999)) else {
        panic!("an absent identity must be not found");
    };
    assert_eq!(error.to_string(), "EPSG:999999 is not in this catalog");
}

#[test]
fn loader_sexagesimal_unit_lookup_refuses_with_its_reason() {
    let catalog = record_catalog();
    let Err(LookupError::NotBuildable { status, error }) = catalog.unit(&test_object_id(2)) else {
        panic!("a sexagesimal pseudo-unit has no engine unit value");
    };
    assert_eq!(status, Status::Current);
    assert!(
        error.to_string().contains("decode_sexagesimal"),
        "the reason must point at the decoder: {error}"
    );
}

#[test]
fn loader_deprecated_unit_reports_its_successor() {
    let catalog = record_catalog();
    let old = match catalog.unit(&test_object_id(3)) {
        Ok(entry) => entry,
        Err(error) => panic!("a deprecated unit still loads: {error}"),
    };
    let Status::Deprecated { successors, reason } = old.status() else {
        panic!("the deprecation must be reported");
    };
    assert_eq!(successors.len(), 1);
    assert_eq!(successors[0].code, 9001);
    assert_eq!(reason, Some("test deprecation"));
}

#[test]
fn loader_ellipsoid_equals_the_core_entry_bit_for_bit() {
    let catalog = record_catalog();
    let loaded = match catalog.ellipsoid(&epsg(7030)) {
        Ok(entry) => entry,
        Err(error) => panic!("WGS 84 must load: {error}"),
    };
    let core = geodesia::catalog::core::wgs84_ellipsoid();
    assert_eq!(loaded.value().id(), core.id());
    assert_eq!(
        loaded.value().semi_major_m().to_bits(),
        core.semi_major_m().to_bits(),
        "the parse of \"6378137\" is exact"
    );
    assert_eq!(
        loaded.value().flattening().to_bits(),
        core.flattening().to_bits(),
        "one division of one correctly rounded parse, as the core computes it"
    );
    assert_eq!(loaded.name(), "WGS 84");
}

#[test]
fn loader_semi_minor_shape_builds_through_the_public_constructor() {
    let catalog = record_catalog();
    let spheroid = match catalog.ellipsoid(&test_object_id(5)) {
        Ok(entry) => entry,
        Err(error) => panic!("the test spheroid must load: {error}"),
    };
    let expected = {
        let b: f64 = match "6356752.3".parse() {
            Ok(value) => value,
            Err(error) => panic!("the text must parse: {error}"),
        };
        (6_378_137.0 - b) / 6_378_137.0
    };
    assert_eq!(spheroid.value().flattening().to_bits(), expected.to_bits());
}

#[test]
fn loader_prime_meridian_decodes_sexagesimal_digits_into_degrees() {
    let catalog = record_catalog();
    let meridian = match catalog.prime_meridian(&test_object_id(6)) {
        Ok(entry) => entry,
        Err(error) => panic!("the test meridian must load: {error}"),
    };
    let expected = match decode_sexagesimal("2.2014025", geodesia::Packing::Dms) {
        Ok(value) => value,
        Err(error) => panic!("the packed value must decode: {error:?}"),
    };
    assert_eq!(
        meridian.value().greenwich_longitude().to_bits(),
        expected.to_bits()
    );
    // The decoded value carries the degree unit, the engine's own.
    assert_eq!(meridian.value().unit().id(), &epsg(9102));
    assert_eq!(meridian.value().unit().kind(), UnitKind::Angular);
}

#[test]
fn loader_datum_carries_ensemble_and_epoch() {
    let catalog = record_catalog();
    let ensemble = match catalog.datum(&epsg(6326)) {
        Ok(entry) => entry,
        Err(error) => panic!("the ensemble must load: {error}"),
    };
    let Some(info) = ensemble.value().ensemble().cloned() else {
        panic!("the ensemble marker must ride in the type");
    };
    assert_eq!(info.accuracy_m().to_bits(), 2.0_f64.to_bits());
    let dynamic = match catalog.datum(&epsg(6322)) {
        Ok(entry) => entry,
        Err(error) => panic!("the dynamic frame must load: {error}"),
    };
    assert_eq!(
        dynamic.value().frame_epoch().map(geodesia::Epoch::value),
        Some(1972.0)
    );
}

#[test]
fn loader_memberless_ensemble_is_the_typed_invalid_record() {
    let catalog = record_catalog();
    let Err(LookupError::InvalidRecord(error)) = catalog.datum(&test_object_id(11)) else {
        panic!("an ensemble without members refuses loudly");
    };
    assert_eq!(error.field(), "ensemble members");
    assert_eq!(error.code(), 11);
}

#[test]
fn loader_crs_builds_with_status_name_and_axis_names() {
    let catalog = record_catalog();
    let crs = match catalog.crs(&test_object_id(21)) {
        Ok(entry) => entry,
        Err(error) => panic!("the geographic CRS must load: {error}"),
    };
    assert_eq!(crs.name(), "test geographic (WGS 84 ensemble)");
    assert_eq!(crs.status(), Status::Current);
    assert_eq!(crs.value().status(), Status::Current);
    assert_eq!(crs.value().datum().id(), &epsg(6326));
    let axes = crs.axis_names();
    assert_eq!(axes.len(), 2);
    assert_eq!(axes[0].name, "Geodetic latitude");
    assert_eq!(axes[0].abbreviation, "Lat");
    assert_eq!(axes[1].orientation, "east");
    // One usage gives the single-box extent.
    assert!(matches!(crs.value().extent(), Some(Extent::BoundingBox(_))));
}

#[test]
fn loader_projected_crs_carries_its_conversion_and_multi_box_extent() {
    let catalog = record_catalog();
    let projected = match catalog.crs(&test_object_id(23)) {
        Ok(entry) => entry,
        Err(error) => panic!("the projected CRS must load: {error}"),
    };
    let CrsDefinition::Projected {
        base, conversion, ..
    } = projected.value().definition()
    else {
        panic!("the record is projected");
    };
    assert_eq!(base.id(), &test_object_id(21));
    assert_eq!(conversion.method(), &epsg(1024));
    assert_eq!(conversion.parameters().len(), 4);
    assert_eq!(
        conversion.parameters()[0].name(),
        "Latitude of natural origin"
    );
    // Two usages give the multi-box extent (D85): inside either box is
    // within; outside both is definitely outside (D6).
    let Some(extent) = projected.value().extent() else {
        panic!("two usages must give an extent");
    };
    assert!(matches!(extent, Extent::Boxes(boxes) if boxes.len() == 2));
    let within_first = extent.contains(-5.0, 45.0);
    assert!(matches!(within_first, Ok(Containment::WithinBoundingBox)));
    let within_second = extent.contains(25.0, 0.0);
    assert!(matches!(within_second, Ok(Containment::WithinBoundingBox)));
    let outside_both = extent.contains(10.0, 20.0);
    assert!(matches!(outside_both, Ok(Containment::Outside)));
}

#[test]
fn loader_transformation_matches_the_core_entry() {
    let catalog = record_catalog();
    let entry = match catalog.transformation(&epsg(1238)) {
        Ok(entry) => entry,
        Err(error) => panic!("the mirror transformation must load: {error}"),
    };
    let loaded = entry.value();
    let core = geodesia::catalog::core::wgs72_to_wgs84();
    // The verbatim-unit parameters reach the method after exactly one
    // parse each, so they match the core's source-traced literals bit for
    // bit.
    let Method::PositionVectorTransformation(loaded_params) = loaded.method() else {
        panic!("the method is Position Vector");
    };
    let Method::PositionVectorTransformation(core_params) = core.method() else {
        panic!("the core entry is Position Vector");
    };
    assert_eq!(loaded_params, core_params);
    assert_eq!(loaded.method_id(), core.method_id());
    assert_eq!(loaded.frame_pair(), core.frame_pair());
    // The loader attributes the figures to the catalog record, never to
    // the caller.
    assert_eq!(
        loaded.parameter_source(),
        &AccuracySource::Catalog(epsg(1238))
    );
    let DefinitionalStatus::Stated { meters, source } = loaded.accuracy().status() else {
        panic!("a transformation states its accuracy");
    };
    assert_eq!(meters.to_bits(), 2.0_f64.to_bits());
    assert_eq!(source, &AccuracySource::Catalog(epsg(1238)));
}

#[test]
fn loader_unimplemented_method_refuses_with_its_identity() {
    let catalog = record_catalog();
    let Err(LookupError::NotBuildable { status, error }) =
        catalog.transformation(&test_object_id(41))
    else {
        panic!("an unimplemented method refuses typed");
    };
    assert_eq!(status, Status::Current);
    let PipelineConstructionError::MethodNotImplemented { method } = error else {
        panic!("the reason is the method, not the record");
    };
    assert_eq!(method, test_object_id(99));
}

#[test]
fn loader_unstated_accuracy_refuses() {
    let catalog = record_catalog();
    let Err(LookupError::NotBuildable { error, .. }) = catalog.transformation(&test_object_id(42))
    else {
        panic!("no stated accuracy, no step");
    };
    assert!(matches!(
        error,
        PipelineConstructionError::AccuracyUnstatable { .. }
    ));
}

#[test]
fn loader_deprecated_transformation_loads_with_its_status() {
    let catalog = record_catalog();
    let entry = match catalog.transformation(&test_object_id(43)) {
        Ok(entry) => entry,
        Err(error) => panic!("a deprecated record still yields its definition: {error}"),
    };
    let Status::Deprecated { successors, .. } = entry.status() else {
        panic!("the deprecation must be reported");
    };
    assert_eq!(successors[0].code, 1238);
    // The status also rides inside the step, so unwrapping the
    // entry cannot lose it.
    assert!(entry.value().status().is_deprecated());
}

#[test]
fn loader_conversion_lookup_through_transformation_refuses() {
    let catalog = record_catalog();
    let Err(LookupError::NotBuildable { error, .. }) = catalog.transformation(&test_object_id(40))
    else {
        panic!("a conversion is not a transformation step");
    };
    assert!(error.to_string().contains("defines a projected CRS"));
}
