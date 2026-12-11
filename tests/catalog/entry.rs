// tests/catalog/entry.rs

//! Entry: the lookup wrapper's accessors, and that unwrapping it cannot
//! lose the status, which also rides inside the object.

use geodesia::ObjectId;
use geodesia::catalog::{Catalog, Status};

use crate::world::{record_catalog, test_object_id};

#[test]
fn entry_accessors_expose_value_status_name_and_catalog() {
    let catalog = record_catalog();
    let entry = match catalog.ellipsoid(&ObjectId::epsg(7030)) {
        Ok(entry) => entry,
        Err(error) => panic!("WGS 84 must load: {error}"),
    };
    assert_eq!(entry.name(), "WGS 84");
    assert_eq!(entry.status(), Status::Current);
    assert_eq!(entry.catalog().dataset, "Test Dataset");
    assert_eq!(entry.value().id(), &ObjectId::epsg(7030));
    let owned = entry.into_value();
    assert_eq!(owned.id(), &ObjectId::epsg(7030));
}

#[test]
fn entry_status_survives_unwrapping_into_the_object() {
    let catalog = record_catalog();
    let entry = match catalog.crs(&test_object_id(22)) {
        Ok(entry) => entry,
        Err(error) => panic!("the deprecated CRS must load: {error}"),
    };
    assert!(entry.status().is_deprecated());
    // The same status rides inside the CRS, so a caller who keeps
    // only the object keeps the deprecation.
    let crs = entry.into_value();
    let Status::Deprecated { successors, reason } = crs.status() else {
        panic!("the object must carry its deprecation");
    };
    assert_eq!(successors[0].code, 21);
    assert_eq!(reason, Some("test deprecation"));
}

#[test]
fn entry_axis_names_are_empty_outside_crs_records() {
    let catalog = record_catalog();
    let crs = match catalog.crs(&test_object_id(20)) {
        Ok(entry) => entry,
        Err(error) => panic!("the CRS must load: {error}"),
    };
    assert_eq!(crs.axis_names().len(), 2);
    // A core-catalog CRS entry carries no axis records; its axis facts
    // live in its documentation.
    let core: &dyn Catalog = geodesia::catalog::core::core_catalog();
    let core_crs = match core.crs(&ObjectId::epsg(4326)) {
        Ok(entry) => entry,
        Err(error) => panic!("the core CRS must answer: {error}"),
    };
    assert!(core_crs.axis_names().is_empty());
}
