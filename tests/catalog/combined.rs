// tests/catalog/combined.rs

//! Combined views: the first catalog holding an identity answers, the
//! entry names the answering catalog, and not-found means no member held
//! the identity.

use geodesia::ObjectId;
use geodesia::catalog::{Catalog, Catalogs, LookupError};

use crate::world::{record_catalog, test_object_id};

#[test]
fn combined_first_member_holding_the_identity_answers() {
    let records = record_catalog();
    let core = geodesia::catalog::core::core_catalog();
    // EPSG:1238 exists in both catalogs (the test world mirrors the core entry),
    // so the member order decides who answers, and the entry says who did.
    let core_first = Catalogs::new(vec![core as &dyn Catalog, &records]);
    let entry = match core_first.transformation(&ObjectId::epsg(1238)) {
        Ok(entry) => entry,
        Err(error) => panic!("the combined view must answer: {error}"),
    };
    assert_eq!(entry.catalog().dataset, "core catalog");
    let records_first = Catalogs::new(vec![&records as &dyn Catalog, core]);
    let entry = match records_first.transformation(&ObjectId::epsg(1238)) {
        Ok(entry) => entry,
        Err(error) => panic!("the combined view must answer: {error}"),
    };
    assert_eq!(entry.catalog().dataset, "Test Dataset");
}

#[test]
fn combined_later_members_answer_what_earlier_ones_lack() {
    let records = record_catalog();
    let core = geodesia::catalog::core::core_catalog();
    let combined = Catalogs::new(vec![core as &dyn Catalog, &records]);
    // Only the core holds EPSG:4326; only the test catalog holds TEST
    // identities.
    let from_core = match combined.crs(&ObjectId::epsg(4326)) {
        Ok(entry) => entry,
        Err(error) => panic!("the core member must answer: {error}"),
    };
    assert_eq!(from_core.catalog().dataset, "core catalog");
    let from_records = match combined.crs(&test_object_id(21)) {
        Ok(entry) => entry,
        Err(error) => panic!("the record member must answer: {error}"),
    };
    assert_eq!(from_records.catalog().dataset, "Test Dataset");
}

#[test]
fn combined_not_found_means_no_member_held_it() {
    let records = record_catalog();
    let core = geodesia::catalog::core::core_catalog();
    let combined = Catalogs::new(vec![core as &dyn Catalog, &records]);
    let Err(LookupError::NotFound { id }) = combined.datum(&ObjectId::epsg(999_999)) else {
        panic!("no member holds the identity");
    };
    assert_eq!(id, ObjectId::epsg(999_999));
}

#[test]
fn combined_typed_refusals_pass_through_unchanged() {
    let records = record_catalog();
    let core = geodesia::catalog::core::core_catalog();
    let combined = Catalogs::new(vec![core as &dyn Catalog, &records]);
    // The grid transformation's refusal is the member's own, not
    // reinterpreted as not-found.
    let Err(LookupError::NotBuildable { .. }) = combined.transformation(&test_object_id(41)) else {
        panic!("the member's typed refusal must pass through");
    };
}

#[test]
fn combined_id_iteration_concatenates_the_members() {
    let records = record_catalog();
    let core = geodesia::catalog::core::core_catalog();
    let combined = Catalogs::new(vec![core as &dyn Catalog, &records]);
    let combined_count = combined.crs_ids().count();
    assert_eq!(
        combined_count,
        core.crs_ids().count() + records.crs_ids().count()
    );
}
